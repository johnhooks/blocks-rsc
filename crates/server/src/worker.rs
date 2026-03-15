use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

use crate::rpc::RpcClient;
use crate::runtime::{self, RequestData, ResponseData};

type WorkRequest = (RequestData, oneshot::Sender<Result<ResponseData, String>>);

/// Default timeout for handler execution. If a handler runs longer
/// than this, V8 execution is terminated and a 500 is returned.
const DEFAULT_HANDLER_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub struct WorkerPool {
    sender: mpsc::Sender<WorkRequest>,
}

impl WorkerPool {
    pub fn new(num_workers: usize, js_dir: PathBuf, rpc_client: RpcClient) -> Self {
        Self::with_timeout(num_workers, js_dir, rpc_client, DEFAULT_HANDLER_TIMEOUT)
    }

    pub fn with_timeout(
        num_workers: usize,
        js_dir: PathBuf,
        rpc_client: RpcClient,
        handler_timeout: Duration,
    ) -> Self {
        let (sender, receiver) = mpsc::channel::<WorkRequest>(256);
        let receiver = Arc::new(tokio::sync::Mutex::new(receiver));
        let js_dir = Arc::new(js_dir);

        for id in 0..num_workers {
            let receiver = Arc::clone(&receiver);
            let js_dir = Arc::clone(&js_dir);
            let rpc_client = rpc_client.clone();
            std::thread::Builder::new()
                .name(format!("js-worker-{id}"))
                .spawn(move || {
                    let rt = match tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    {
                        Ok(rt) => rt,
                        Err(e) => {
                            eprintln!("js-worker-{id}: tokio init failed: {e}");
                            return;
                        }
                    };

                    rt.block_on(async move {
                        loop {
                            let work = {
                                let mut rx = receiver.lock().await;
                                rx.recv().await
                            };

                            let Some((request, reply)) = work else {
                                break;
                            };

                            // Catch panics in isolate handling so one bad
                            // request doesn't kill the worker thread.
                            let result = match std::panic::catch_unwind(
                                AssertUnwindSafe(|| {
                                    handle_in_isolate(
                                        &js_dir,
                                        request,
                                        rpc_client.clone(),
                                        handler_timeout,
                                    )
                                }),
                            ) {
                                Ok(future) => future.await,
                                Err(panic) => {
                                    let msg = panic
                                        .downcast_ref::<String>()
                                        .map(|s| s.as_str())
                                        .or_else(|| panic.downcast_ref::<&str>().copied())
                                        .unwrap_or("unknown panic");
                                    eprintln!("js-worker-{id}: isolate panicked: {msg}");
                                    Err(format!("worker panic: {msg}"))
                                }
                            };

                            let _ = reply.send(result);
                        }
                    });
                })
                .expect("failed to spawn worker thread");
        }

        Self { sender }
    }

    pub async fn dispatch(&self, request: RequestData) -> Result<ResponseData, String> {
        let (tx, rx) = oneshot::channel();
        self.sender
            .send((request, tx))
            .await
            .map_err(|_| "worker pool shut down".to_string())?;
        rx.await.map_err(|_| "worker dropped".to_string())?
    }
}

async fn handle_in_isolate(
    js_dir: &PathBuf,
    request: RequestData,
    rpc_client: RpcClient,
    timeout: Duration,
) -> Result<ResponseData, String> {
    let main_module = runtime::handler_module_specifier(js_dir);
    let mut rt = runtime::create_runtime(request, rpc_client);

    let mod_id = rt
        .load_main_es_module(&main_module)
        .await
        .map_err(|e| format!("Module load error: {e}"))?;

    // Get a thread-safe handle to terminate execution on timeout.
    // This is the same pattern deno uses for its terminate_execution tests.
    // We use an OS thread (not tokio::spawn) because a synchronous infinite
    // loop in V8 blocks the current-thread tokio runtime, preventing a
    // tokio timer task from ever being polled.
    let isolate_handle = rt.v8_isolate().thread_safe_handle();
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancelled_clone = Arc::clone(&cancelled);
    std::thread::spawn(move || {
        std::thread::sleep(timeout);
        if !cancelled_clone.load(Ordering::Relaxed) {
            isolate_handle.terminate_execution();
        }
    });

    // Follow deno's evaluate_module pattern: use biased select! so that
    // if mod_evaluate completes first (sync module), we return immediately
    // without waiting for the event loop. If the event loop finishes first
    // (async module with TLA), check its result then await mod_evaluate.
    let mut receiver = rt.mod_evaluate(mod_id);
    let eval_result = tokio::select! {
        biased;

        result = &mut receiver => {
            result.map_err(|e| format!("Module eval error: {e}"))
        }

        event_loop_result = rt.run_event_loop(Default::default()) => {
            event_loop_result.map_err(|e| format!("Event loop error: {e}"))?;
            receiver.await.map_err(|e| format!("Module eval error: {e}"))
        }
    };

    // Signal the timer thread to skip termination — handler finished in time.
    cancelled.store(true, Ordering::Relaxed);

    // If V8 was terminated, the error message contains "execution terminated".
    if let Err(ref e) = eval_result {
        if e.contains("execution terminated") {
            return Err("Handler timed out".into());
        }
    }

    eval_result?;

    runtime::extract_response(&mut rt)
        .ok_or_else(|| "JS handler did not send a response".into())
}

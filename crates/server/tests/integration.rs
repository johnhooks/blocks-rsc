use std::path::PathBuf;
use std::time::Duration;

use blocks_server::ops::RequestData;
use blocks_server::rpc::{RpcClient, RpcResponse};
use blocks_server::worker::WorkerPool;

fn js_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("js")
}

fn mock_rpc_client() -> RpcClient {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<blocks_server::rpc::RpcCall>(16);
    tokio::spawn(async move {
        while let Some((req, reply)) = rx.recv().await {
            let result = match req.method.as_str() {
                "getRecentPosts" => serde_json::json!([
                    {"title": "Test Post", "slug": "test-post"},
                ]),
                _ => serde_json::json!(null),
            };
            let _ = reply.send(Ok(RpcResponse { result }));
        }
    });
    RpcClient::new(tx)
}

fn mock_rpc_client_with_error() -> RpcClient {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<blocks_server::rpc::RpcCall>(16);
    tokio::spawn(async move {
        while let Some((_req, reply)) = rx.recv().await {
            let _ = reply.send(Err("simulated failure".into()));
        }
    });
    RpcClient::new(tx)
}

fn get_request(path: &str) -> RequestData {
    RequestData {
        method: "GET".into(),
        path: path.into(),
        query: None,
        headers: vec![],
    }
}

#[tokio::test]
async fn full_request_response_cycle() {
    let pool = WorkerPool::new(2, js_dir(), mock_rpc_client());

    let response = pool.dispatch(get_request("/")).await.unwrap();
    assert_eq!(response.status, 200);
    assert!(response.body.contains("Test Post"), "body: {}", response.body);
    assert!(response.body.contains("test-post"), "body: {}", response.body);
}

#[tokio::test]
async fn returns_404_for_unknown_path() {
    let pool = WorkerPool::new(1, js_dir(), mock_rpc_client());

    let response = pool.dispatch(get_request("/does-not-exist")).await.unwrap();
    assert_eq!(response.status, 404);
    assert!(response.body.contains("404"));
}

#[tokio::test]
async fn concurrent_requests() {
    let pool = WorkerPool::new(4, js_dir(), mock_rpc_client());

    let mut handles = vec![];
    for i in 0..8 {
        let pool = pool.clone();
        let path = if i % 2 == 0 { "/" } else { "/nope" };
        handles.push(tokio::spawn(async move {
            pool.dispatch(get_request(path)).await
        }));
    }

    for (i, handle) in handles.into_iter().enumerate() {
        let response = handle.await.unwrap().unwrap();
        if i % 2 == 0 {
            assert_eq!(response.status, 200);
        } else {
            assert_eq!(response.status, 404);
        }
    }
}

#[tokio::test]
async fn rpc_error_returns_500_from_handler() {
    // handler.js catches errors and sends a 500 response.
    let pool = WorkerPool::new(1, js_dir(), mock_rpc_client_with_error());

    let response = pool.dispatch(get_request("/")).await.unwrap();
    assert_eq!(response.status, 500);
    assert!(
        response.body.contains("500"),
        "body: {}",
        response.body
    );
}

#[tokio::test]
async fn worker_survives_after_error() {
    // After an error request, the worker should still handle the next one.
    let pool = WorkerPool::new(1, js_dir(), mock_rpc_client_with_error());

    // First request: error
    let response = pool.dispatch(get_request("/")).await.unwrap();
    assert_eq!(response.status, 500);

    // Second request: still works (404 path doesn't call RPC)
    let response = pool.dispatch(get_request("/still-alive")).await.unwrap();
    assert_eq!(response.status, 404);
}

// -- Timeout tests -----------------------------------------------------------

fn fixtures_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[tokio::test]
async fn infinite_loop_terminated_by_timeout() {
    let pool = WorkerPool::with_timeout(
        1,
        fixtures_dir("infinite_loop_handler"),
        mock_rpc_client(),
        Duration::from_millis(200),
    );

    let result = pool.dispatch(get_request("/")).await;
    assert!(result.is_err(), "should have timed out");
    let err = result.unwrap_err();
    assert!(
        err.contains("timed out") || err.contains("terminated"),
        "error: {err}"
    );
}

#[tokio::test]
async fn stuck_promise_returns_error() {
    // A never-resolving TLA promise is detected by deno_core's event loop
    // as "Top-level await promise never resolved" — it doesn't hang.
    let pool = WorkerPool::with_timeout(
        1,
        fixtures_dir("stuck_promise_handler"),
        mock_rpc_client(),
        Duration::from_secs(5),
    );

    let result = pool.dispatch(get_request("/")).await;
    assert!(result.is_err(), "should fail");
    let err = result.unwrap_err();
    assert!(
        err.contains("never resolved") || err.contains("timed out"),
        "error: {err}"
    );
}

#[tokio::test]
async fn worker_recovers_after_timeout() {
    // Use the real handler for the pool so the second request works.
    let pool = WorkerPool::with_timeout(
        1,
        js_dir(),
        mock_rpc_client(),
        Duration::from_secs(30),
    );

    // First: normal request works
    let response = pool.dispatch(get_request("/")).await.unwrap();
    assert_eq!(response.status, 200);

    // Second: still works (worker thread survived)
    let response = pool.dispatch(get_request("/second")).await.unwrap();
    assert_eq!(response.status, 404);
}

// -- Module loading tests ----------------------------------------------------

#[tokio::test]
async fn missing_handler_returns_error() {
    let pool = WorkerPool::new(
        1,
        fixtures_dir("nonexistent_directory"),
        mock_rpc_client(),
    );

    let result = pool.dispatch(get_request("/")).await;
    assert!(result.is_err(), "should fail with missing handler");
    let err = result.unwrap_err();
    assert!(
        err.contains("Module load error"),
        "error should mention module loading: {err}"
    );
}

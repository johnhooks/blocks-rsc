mod ops;
mod rpc;
mod runtime;
mod worker;

use axum::{Router, extract::State};
use std::net::SocketAddr;
use std::path::PathBuf;
use rpc::{RpcClient, RpcResponse};
use worker::WorkerPool;

#[tokio::main]
async fn main() {
    let js_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("js");

    // RPC channel: workers send requests, main process handles them.
    let (rpc_tx, mut rpc_rx) = tokio::sync::mpsc::channel::<rpc::RpcCall>(256);
    tokio::spawn(async move {
        while let Some((req, reply)) = rpc_rx.recv().await {
            // Stub handler — replace with SQLite queries.
            let result = match req.method.as_str() {
                "getRecentPosts" => serde_json::json!([
                    {"title": "Hello World", "slug": "hello-world"},
                    {"title": "Second Post", "slug": "second-post"},
                ]),
                _ => serde_json::json!(null),
            };
            let _ = reply.send(Ok(RpcResponse { result }));
        }
    });

    let rpc_client = RpcClient::new(rpc_tx);
    let pool = WorkerPool::new(4, js_dir, rpc_client);

    let app = Router::new()
        .fallback(handle_request)
        .with_state(pool);

    let addr = SocketAddr::from(([127, 0, 0, 1], 3000));
    println!("listening on {addr}");

    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn handle_request(
    State(pool): State<WorkerPool>,
    req: axum::extract::Request,
) -> axum::response::Response {
    let request_data = runtime::RequestData {
        method: req.method().to_string(),
        path: req.uri().path().to_string(),
        query: req.uri().query().map(|s| s.to_string()),
        headers: req
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
            .collect(),
    };

    match pool.dispatch(request_data).await {
        Ok(response_data) => {
            let mut builder = axum::response::Response::builder()
                .status(response_data.status);

            for (key, value) in &response_data.headers {
                builder = builder.header(key.as_str(), value.as_str());
            }

            builder
                .body(axum::body::Body::from(response_data.body))
                .unwrap()
        }
        Err(e) => axum::response::Response::builder()
            .status(500)
            .header("content-type", "text/plain")
            .body(axum::body::Body::from(format!("Internal error: {e}")))
            .unwrap(),
    }
}

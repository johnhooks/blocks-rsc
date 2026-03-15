use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, Serialize, Deserialize)]
pub struct RpcRequest {
    pub method: String,
    pub params: serde_json::Value,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RpcResponse {
    pub result: serde_json::Value,
}

pub type RpcCall = (RpcRequest, oneshot::Sender<Result<RpcResponse, String>>);

/// Handle held by each worker to send RPCs to the main process.
#[derive(Clone)]
pub struct RpcClient {
    sender: mpsc::Sender<RpcCall>,
}

impl RpcClient {
    pub fn new(sender: mpsc::Sender<RpcCall>) -> Self {
        Self { sender }
    }

    pub async fn call(
        &self,
        method: String,
        params: serde_json::Value,
    ) -> Result<RpcResponse, String> {
        let (tx, rx) = oneshot::channel();
        self.sender
            .send((RpcRequest { method, params }, tx))
            .await
            .map_err(|_| "RPC channel closed".to_string())?;
        rx.await.map_err(|_| "RPC response dropped".to_string())?
    }
}

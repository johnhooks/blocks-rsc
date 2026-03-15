use std::cell::RefCell;
use std::rc::Rc;

use deno_core::{extension, op2, OpState};
use deno_error::JsErrorBox;
use serde::{Deserialize, Serialize};

use crate::rpc::RpcClient;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestData {
    pub method: String,
    pub path: String,
    pub query: Option<String>,
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseData {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

#[op2]
#[serde]
pub fn op_get_request(state: &mut OpState) -> Result<RequestData, JsErrorBox> {
    state
        .try_borrow::<RequestData>()
        .cloned()
        .ok_or_else(|| JsErrorBox::generic("no request in op state"))
}

#[op2]
pub fn op_send_response(state: &mut OpState, #[serde] response: ResponseData) {
    state.put(response);
}

#[op2(fast)]
pub fn op_log(#[string] msg: String) {
    println!("[js] {msg}");
}

#[op2]
#[serde]
pub async fn op_rpc_call(
    state: Rc<RefCell<OpState>>,
    #[string] method: String,
    #[serde] params: serde_json::Value,
) -> Result<serde_json::Value, JsErrorBox> {
    let client = {
        let state = state.borrow();
        state
            .try_borrow::<RpcClient>()
            .ok_or_else(|| JsErrorBox::generic("no RPC client in op state"))?
            .clone()
    };
    let response = client
        .call(method, params)
        .await
        .map_err(|e| JsErrorBox::generic(e))?;
    Ok(response.result)
}

extension!(
    blocks_ext,
    ops = [op_get_request, op_send_response, op_log, op_rpc_call],
);

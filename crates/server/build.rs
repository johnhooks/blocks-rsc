use std::cell::RefCell;
use std::rc::Rc;

use deno_core::extension;
use deno_core::snapshot::{create_snapshot, CreateSnapshotOptions};
use deno_core::{op2, OpState};
use deno_error::JsErrorBox;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;

// Op declarations must be duplicated here for snapshot creation.
// Keep in sync with src/ops.rs.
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
    _state: Rc<RefCell<OpState>>,
    #[string] _method: String,
    #[serde] _params: serde_json::Value,
) -> Result<serde_json::Value, JsErrorBox> {
    unreachable!("not called during snapshot creation")
}

fn main() {
    // Extension for snapshot: ops + entry point that evaluates web API modules
    extension!(
        blocks_ext,
        ops = [op_get_request, op_send_response, op_log, op_rpc_call],
        esm_entry_point = "ext:blocks_ext/js/bootstrap.js",
        esm = ["js/bootstrap.js"],
    );

    let snapshot = create_snapshot(
        CreateSnapshotOptions {
            cargo_manifest_dir: env!("CARGO_MANIFEST_DIR"),
            startup_snapshot: None,
            extensions: vec![
                deno_webidl::deno_webidl::init(),
                deno_web::deno_web::init(Default::default(), None, Default::default()),
                blocks_ext::init(),
            ],
            with_runtime_cb: None,
            skip_op_registration: false,
            extension_transpiler: None,
        },
        None,
    )
    .expect("failed to create V8 snapshot");

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out_dir.join("BLOCKS_SNAPSHOT.bin"), snapshot.output)
        .expect("failed to write snapshot");

    for path in snapshot.files_loaded_during_snapshot {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    println!("cargo:rerun-if-changed=build.rs");
}

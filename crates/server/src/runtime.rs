use std::path::Path;
use std::rc::Rc;

use deno_core::FsModuleLoader;
use deno_core::ModuleSpecifier;
use deno_core::{JsRuntime, RuntimeOptions};

pub use crate::ops::{RequestData, ResponseData, blocks_ext};
use crate::rpc::RpcClient;

static BLOCKS_SNAPSHOT: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/BLOCKS_SNAPSHOT.bin"));

pub fn handler_module_specifier(js_dir: &Path) -> ModuleSpecifier {
    let handler_path = js_dir.join("handler.js");
    ModuleSpecifier::from_file_path(&handler_path)
        .expect("failed to create module specifier from handler path")
}

pub fn create_runtime(request: RequestData, rpc_client: RpcClient) -> JsRuntime {
    let runtime = JsRuntime::new(RuntimeOptions {
        startup_snapshot: Some(BLOCKS_SNAPSHOT),
        extensions: vec![
            deno_webidl::deno_webidl::init(),
            deno_web::deno_web::init(Default::default(), None, Default::default()),
            blocks_ext::init(),
        ],
        module_loader: Some(Rc::new(FsModuleLoader)),
        ..Default::default()
    });

    runtime.op_state().borrow_mut().put(request);
    runtime.op_state().borrow_mut().put(rpc_client);
    runtime
}

pub fn extract_response(runtime: &mut JsRuntime) -> Option<ResponseData> {
    runtime.op_state().borrow_mut().try_take::<ResponseData>()
}

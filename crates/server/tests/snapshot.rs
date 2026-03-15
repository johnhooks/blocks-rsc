use std::rc::Rc;

use deno_core::{FsModuleLoader, JsRuntime, RuntimeOptions};

static BLOCKS_SNAPSHOT: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/BLOCKS_SNAPSHOT.bin"));

fn create_snapshot_runtime() -> JsRuntime {
    JsRuntime::new(RuntimeOptions {
        startup_snapshot: Some(BLOCKS_SNAPSHOT),
        extensions: vec![
            deno_webidl::deno_webidl::init(),
            deno_web::deno_web::init(Default::default(), None, Default::default()),
            blocks_server::ops::blocks_ext::init(),
        ],
        module_loader: Some(Rc::new(FsModuleLoader)),
        ..Default::default()
    })
}

#[test]
fn snapshot_has_ops() {
    let mut rt = create_snapshot_runtime();

    rt.execute_script(
        "test.js",
        r#"
        const ops = Deno.core.ops;
        const required = ["op_get_request", "op_send_response", "op_log", "op_rpc_call"];
        for (const name of required) {
            if (typeof ops[name] !== "function") {
                throw new Error(`missing op: ${name}, got ${typeof ops[name]}`);
            }
        }
        "#,
    )
    .unwrap();
}

#[test]
fn snapshot_loads_from_binary() {
    // Verify we can create multiple runtimes from the same snapshot.
    for _ in 0..3 {
        let mut rt = create_snapshot_runtime();
        rt.execute_script(
            "test.js",
            r#"
            if (typeof Deno.core.ops !== "object") {
                throw new Error("runtime has no ops");
            }
            "#,
        )
        .unwrap();
    }
}

#[test]
fn snapshot_has_console() {
    let mut rt = create_snapshot_runtime();

    rt.execute_script(
        "test.js",
        r#"
        if (typeof console !== "object") throw new Error("no console");
        if (typeof console.log !== "function") throw new Error("no console.log");
        if (typeof console.error !== "function") throw new Error("no console.error");
        if (typeof console.warn !== "function") throw new Error("no console.warn");
        // Actually call it to verify it doesn't throw.
        console.log("snapshot console test");
        "#,
    )
    .unwrap();
}

#[test]
fn snapshot_has_deno_core() {
    // Verify the Deno.core namespace is available with key methods.
    let mut rt = create_snapshot_runtime();

    rt.execute_script(
        "test.js",
        r#"
        if (typeof Deno !== "object") throw new Error("no Deno");
        if (typeof Deno.core !== "object") throw new Error("no Deno.core");
        if (typeof Deno.core.print !== "function") throw new Error("no core.print");
        "#,
    )
    .unwrap();
}

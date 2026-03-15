# Phase 2a: Switch from JsRuntime to MainWorker

## Context

Phase 1 used `deno_core::JsRuntime` directly — a bare V8 isolate with no standard APIs. This worked for a hand-written `handler.js` but creates problems going forward:

- **No ES module loading** — we can't `import` anything. Vite outputs ESM, React Router expects ESM.
- **No web APIs** — no `console`, `TextEncoder`, `URL`, `fetch`, `ReadableStream`, etc. React and its ecosystem expect these.
- **No permission system** — we want deny-all sandboxing for the renderer and configurable permissions for plugins later.

All of these come for free with `deno_runtime::MainWorker`. It wraps `JsRuntime` with Deno's full API surface — module loading, web platform APIs, and the permission system. It's a library crate, not the CLI.

## What Changes

| Before (deno_core) | After (deno_runtime) |
|---|---|
| `JsRuntime::new()` | `MainWorker::bootstrap_from_options()` |
| `execute_script("handleRequest()")` | `execute_main_module(&specifier)` |
| No imports possible | Full ES module resolution |
| No web APIs | console, URL, TextEncoder, fetch, streams, etc. |
| No permissions | `PermissionsContainer` — deny-all for renderer |
| Custom ops only | Deno's full op set + our custom ops |
| ~3 lines to create | ~40 lines of boilerplate |

## What Stays the Same

- **Axum HTTP server** — unchanged
- **Worker thread pool with channel dispatch** — unchanged
- **Fresh isolate per request** — unchanged (create MainWorker, handle request, drop)
- **Our custom ops** — `op_get_request`, `op_send_response`, `op_log` — registered as an extension
- **The request/response flow** — Axum → channel → worker thread → JS → response → channel → Axum

## Dependencies

```toml
# crates/server/Cargo.toml
[dependencies]
deno_runtime = "0.197"     # replaces deno_core
deno_core = "0.390"        # still needed for extension!, op2, OpState
tokio = { version = "1", features = ["full"] }
axum = "0.8"
serde = { version = "1", features = ["derive"] }
serde_json = "1"

[build-dependencies]
deno_core = "0.390"
```

`deno_runtime` re-exports `deno_core`, but we keep the explicit `deno_core` dependency for the `extension!` and `op2` macros.

**Note:** `deno_runtime` pulls in a lot — `deno_fetch`, `deno_net`, `deno_fs`, `deno_node`, `deno_crypto`, etc. First build will be slower. This is the trade-off for getting the full platform.

## MainWorker Construction

The `MainWorker::bootstrap_from_options()` signature requires three things:

1. **`main_module: &ModuleSpecifier`** — the entry point URL (e.g., `file:///path/to/handler.js`)
2. **`WorkerServiceOptions`** — services (module loader, permissions, filesystem, etc.)
3. **`WorkerOptions`** — runtime config (bootstrap options, extensions, snapshot, etc.)

### Minimal Construction

```rust
use deno_runtime::worker::{MainWorker, WorkerOptions, WorkerServiceOptions};
use deno_runtime::permissions::PermissionsContainer;
use deno_runtime::deno_permissions::PermissionsOptions;
use deno_runtime::BootstrapOptions;

fn create_worker(request: RequestData) -> MainWorker {
    let main_module = ModuleSpecifier::parse("file:///handler.js").unwrap();

    let services = WorkerServiceOptions {
        module_loader: Rc::new(our_module_loader),
        permissions: PermissionsContainer::allow_all(),  // start permissive, lock down later
        fs: Arc::new(deno_runtime::deno_fs::RealFs),
        blob_store: Arc::new(deno_web::BlobStore::default()),
        broadcast_channel: deno_broadcast_channel::InMemoryBroadcastChannel::default(),
        feature_checker: Arc::new(Default::default()),
        node_services: None,          // no Node.js compat needed
        npm_process_state_provider: None,
        root_cert_store_provider: None,
        fetch_dns_resolver: Default::default(),
        shared_array_buffer_store: None,
        compiled_wasm_module_store: None,
        v8_code_cache: None,
        bundle_provider: None,
    };

    let options = WorkerOptions {
        bootstrap: BootstrapOptions::default(),
        extensions: vec![blocks_ext::init()],  // our custom ops
        startup_snapshot: None,  // no snapshot for now
        ..Default::default()
    };

    let mut worker = MainWorker::bootstrap_from_options(
        &main_module,
        services,
        options,
    );

    // Inject request data into op state
    worker.js_runtime.op_state().borrow_mut().put(request);

    worker
}
```

### Module Loader

For this phase, we need a simple module loader that can resolve `file://` URLs. Two options:

1. **`FsModuleLoader`** from `deno_core` — loads files from disk by URL. Simple, works for local files.
2. **Custom loader** — for loading from embedded assets later.

Start with `FsModuleLoader`. It's one line: `Rc::new(deno_core::FsModuleLoader)`.

### Permissions

For the renderer, deny-all:
```rust
PermissionsContainer::new(
    deno_permissions::Permissions::none_without_prompt()
)
```

This means the JS environment can't read files, can't fetch URLs, can't spawn processes. It can only call our custom ops. Same sandbox as Phase 1, but enforced by Deno's permission system instead of by absence of APIs.

**For this phase, start with `allow_all()`** to avoid permission errors while getting things working. Lock down after.

## Updated handler.js

The handler stays mostly the same, but now it's an ES module:

```javascript
// handler.js — now an ES module (can use import/export)
const { op_get_request, op_send_response } = Deno.core.ops;

export function handleRequest() {
  const req = op_get_request();

  if (req.path === "/") {
    op_send_response({
      status: 200,
      headers: [["content-type", "text/html; charset=utf-8"]],
      body: "<h1>Diamond</h1><p>It works.</p>",
    });
  } else {
    op_send_response({
      status: 404,
      headers: [["content-type", "text/html; charset=utf-8"]],
      body: "<h1>404</h1><p>Not found.</p>",
    });
  }
}

// Auto-execute on module load
handleRequest();
```

Key difference: ops are destructured at the top level now. With `MainWorker`, ops are registered before the module loads (unlike snapshot creation where JS runs before ops exist). The module auto-executes `handleRequest()` on load — no need for `execute_script("handleRequest()")`.

## Updated worker.rs

```rust
fn handle_in_isolate(request: RequestData) -> Result<ResponseData, String> {
    // MainWorker needs an async context
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        let mut worker = create_worker(request);

        let main_module = ModuleSpecifier::parse("file:///path/to/handler.js").unwrap();
        worker.execute_main_module(&main_module).await
            .map_err(|e| format!("Module error: {e}"))?;
        worker.run_event_loop(false).await
            .map_err(|e| format!("Event loop error: {e}"))?;

        let response = worker.js_runtime
            .op_state()
            .borrow_mut()
            .try_take::<ResponseData>();

        response.ok_or_else(|| "JS handler did not send a response".into())
    })
}
```

Note: each worker thread already has its own tokio runtime, so this integrates into the existing worker pool structure.

## Snapshot Decision

**Drop snapshots for this phase.** `MainWorker` can use snapshots, but `deno_runtime` has its own built-in snapshot containing all the Deno standard APIs. Layering our snapshot on top adds complexity. Without snapshots, isolate creation is slower (~50-100ms instead of ~1-5ms) but correctness is easier to verify.

Re-add snapshots in a later phase once everything works. The snapshot story with `MainWorker` is: the `deno_runtime` crate ships a snapshot of all the built-in JS. Our handler loads as a module on top of that.

## Build Changes

### build.rs

Simplified — no snapshot generation needed:

```rust
fn main() {
    // Just track handler.js for rebuild
    println!("cargo:rerun-if-changed=js/handler.js");
}
```

### Cargo.toml

Remove `deno_core` from `[build-dependencies]` since we're not creating snapshots.

## Implementation Steps

### Step 1: Add deno_runtime dependency
- Add `deno_runtime` to `Cargo.toml`
- `cargo check` to verify it resolves (will download a lot)
- Expect: compiles but nothing uses it yet

### Step 2: Create MainWorker in runtime.rs
- Replace `create_runtime()` with `create_worker()` that returns `MainWorker`
- Use `FsModuleLoader` and `PermissionsContainer::allow_all()`
- Register `blocks_ext` as an extension
- Keep `extract_response()` — it accesses `worker.js_runtime.op_state()` the same way

### Step 3: Update worker.rs
- Change `handle_in_isolate()` to use `execute_main_module()` + `run_event_loop()`
- The handler.js path needs to be a `file://` URL pointing to the actual file on disk
- For now, hardcode or pass via config. Later, embed in binary.

### Step 4: Update handler.js
- Move op destructuring to top level (safe now — ops exist before module loads)
- Make it auto-execute on load
- Verify it works as an ES module

### Step 5: Simplify build.rs
- Remove snapshot generation
- Just `cargo:rerun-if-changed` for the JS file

### Step 6: Test end-to-end
- `cargo run`
- `curl http://localhost:3000/` → same output as Phase 1
- `curl http://localhost:3000/foo` → 404
- Verify `console.log()` works from JS (it should — MainWorker provides it)

### Step 7: Lock down permissions
- Switch from `allow_all()` to `none_without_prompt()`
- Verify the handler still works (it only uses custom ops, not Deno APIs)
- Verify that adding `fetch()` to handler.js fails with a permission error

## What This Enables

After this phase:
- `import` works in JS — we can load Vite's ESM output
- Web APIs exist — React can use `TextEncoder`, `console`, `URL`, etc.
- Permission system is in place — renderer is sandboxed
- The path to Vite integration is clear (Phase 2b)

## Risks

### 1. MainWorker boilerplate
`WorkerServiceOptions` has ~15 fields. Many can be defaulted/stubbed, but the type parameters for npm resolution (`TInNpmPackageChecker`, `TNpmPackageFolderResolver`, `TExtNodeSys`) require concrete types even if we don't use npm. May need to create stub implementations.

### 2. Performance without snapshots
Creating a MainWorker without a custom snapshot means Deno's built-in JS bootstrap runs on every request. This is probably 50-100ms instead of 1-5ms. Acceptable for a spike, not for production. Snapshots come back later.

### 3. Handler location
With `JsRuntime` + snapshot, handler.js was compiled into the binary. With `MainWorker` + `FsModuleLoader`, handler.js is loaded from disk at runtime. The binary needs to know where to find it. Options:
- Hardcode a relative path (fine for development)
- Embed as a string and write to a temp file (hacky)
- Implement a custom `ModuleLoader` that loads from embedded bytes (correct, but more work)

**Start with a hardcoded path. Fix it properly when we integrate Vite output.**

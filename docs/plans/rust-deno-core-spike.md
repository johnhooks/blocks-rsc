# Phase 1 Spike: Rust + deno_runtime Embedded V8 HTTP Server

## Context

The blocks-rsc blog engine needs a runtime that can serve HTTP, manage a database, and route page requests into sandboxed V8 isolates for JavaScript rendering. We embed `deno_runtime` (which wraps `deno_core`) directly in Rust — giving us in-process V8 isolates, V8 snapshots for fast startup, Deno's permission system for sandboxing, and the ability to pass Request/Response objects without serialization boundaries.

This spike proves the foundational flow: HTTP request arrives at Rust (Axum), gets routed into a sandboxed V8 isolate, JS handler produces a response, Rust returns it to the client. No React, no database, no RPC yet — just the bridge.

## Why deno_runtime (not just deno_core)

`deno_core` gives us raw V8 + ops but no module loading, no permissions, no standard APIs. `deno_runtime` adds:

- **Permissions system** — `Permissions::none_without_prompt()` for deny-all sandboxing, configurable per-plugin permissions later
- **ES module imports** — built-in module resolution including npm specifiers
- **Two isolation tiers** planned:
  - **Page rendering**: deny-all permissions, pure sandbox. Request in, HTML out.
  - **Plugins**: configurable permissions per plugin (e.g., theme gets fs read to its directory, syndication plugin gets net access to specific hosts)

For the spike, we use `JsRuntime` directly (re-exported from `deno_core` via `deno_runtime`) since `MainWorker` requires service boilerplate we don't need yet. The ops, extensions, and snapshot patterns are identical — switching to `MainWorker` later is mechanical.

## Location

`~/Projects/blocks-rsc/` — the Cargo workspace lives alongside the docs.

## Architecture

```
Browser → Axum (tokio) → channel → Worker Thread → JsRuntime (from snapshot) → Response → channel → Axum → Browser
```

- **Axum** handles HTTP on the main tokio runtime
- **Worker threads** (std::thread, not tokio tasks) each run their own single-threaded tokio runtime
- **JsRuntime is !Send** — it cannot cross thread boundaries, so each worker thread creates fresh isolates
- **Fresh isolate per request** — create from V8 snapshot, handle request, dispose. No state leaks between requests. Same model as Cloudflare Workers.
- **V8 snapshot** generated at compile time via `build.rs` — JS is pre-compiled, heap state captured. Isolate creation from snapshot is fast (~1-5ms).

### Request Flow

1. Axum handler receives `Request`
2. Serializes to `RequestData` (method, path, headers, query)
3. Sends `(RequestData, oneshot::Sender)` to a worker thread via mpsc channel
4. Worker thread creates a fresh `JsRuntime` from snapshot
5. Puts `RequestData` into `OpState`
6. Calls `handleRequest()` in JS
7. JS calls `op_get_request()` to read request, `op_send_response()` to write response
8. Worker extracts `ResponseData` from `OpState`, sends back via oneshot
9. `JsRuntime` is dropped (disposed)
10. Axum handler builds HTTP response and returns

## Project Structure

```
~/Projects/blocks-rsc/
├── Cargo.toml                 # workspace root
├── crates/
│   └── server/
│       ├── Cargo.toml
│       ├── build.rs           # V8 snapshot generation
│       ├── src/
│       │   ├── main.rs        # Axum server setup
│       │   ├── runtime.rs     # JsRuntime creation, extension definition
│       │   ├── ops.rs         # op_get_request, op_send_response, op_log
│       │   └── worker.rs      # Worker thread pool, channel dispatch
│       └── js/
│           └── handler.js     # JS request handler (trivial for spike)
├── docs/                      # existing docs
└── CLAUDE.md
```

## Dependencies

```toml
# crates/server/Cargo.toml
[dependencies]
deno_core = "0.390"
tokio = { version = "1", features = ["full"] }
axum = "0.8"
serde = { version = "1", features = ["derive"] }
serde_json = "1"

[build-dependencies]
deno_core = "0.390"
```

**Note:** We depend on `deno_core` directly for the spike. When we add plugin permissions, we'll add `deno_runtime` and use `MainWorker` + `PermissionsContainer`.

**Reference**: `~/Projects/deno/` — the Deno source. Useful for understanding how `deno_core` ops, extensions, and snapshots work in practice.

## Ops (the sandbox boundary)

Three ops define the entire JS API:

- **`op_get_request`** — JS calls this to receive the current request (method, path, headers, query)
- **`op_send_response`** — JS calls this to send a response (status, headers, body)
- **`op_log`** — JS calls this to print to stdout (debugging convenience)

Registered via `deno_core::extension!` macro.

## JS Handler (trivial for spike)

```javascript
const { op_get_request, op_send_response } = Deno.core.ops;

globalThis.handleRequest = function() {
  const req = op_get_request();

  if (req.path === "/") {
    op_send_response({
      status: 200,
      headers: [["content-type", "text/html; charset=utf-8"]],
      body: "<h1>Diamond</h1><p>It works.</p>"
    });
  } else {
    op_send_response({
      status: 404,
      headers: [["content-type", "text/html; charset=utf-8"]],
      body: "<h1>404</h1>"
    });
  }
};
```

## Implementation Steps

1. **Workspace scaffold** — Create Cargo workspace at repo root, `crates/server` with Axum hello world. Verify: `cargo run`, curl returns "hello".

2. **deno_core hello world** — Add deno_core, create a JsRuntime, execute `1 + 1`, print result. Verify: prints `2`.

3. **Ops and extension** — Define `op_get_request`, `op_send_response`, `op_log`. Create `handler.js`. Register extension. Test: create runtime, inject fake request, call `handleRequest()`, verify response in op state.

4. **Worker thread pool** — Spawn N std::threads, each with own single-threaded tokio runtime. Channel-based dispatch. Fresh JsRuntime from snapshot per request. Test: dispatch request from main, get response back.

5. **Wire Axum to workers** — Replace hello world handler with real dispatch. Test: full curl flow.

6. **V8 snapshots via build.rs** — Generate snapshot at compile time, load at runtime. Verify: behavior unchanged, startup faster.

## Verification

```bash
cargo build                              # first build ~5-10min (V8)
cargo run                                # starts on :3000
curl http://localhost:3000/              # → "<h1>Diamond</h1>..."
curl http://localhost:3000/anything      # → 404
curl -s -o /dev/null -w '%{http_code}' http://localhost:3000/  # → 200
```

## What Comes After (not in this spike)

- Switch from `JsRuntime` to `MainWorker` with `PermissionsContainer` for plugin isolation
- Plugin permission tiers (deny-all for rendering, configurable for plugins)
- RPC ops for SQLite queries (`op_rpc_get_post`, etc.)
- Streaming responses for RSC (`op_start_response` / `op_write_chunk` / `op_end_response`)
- ES module loading for multi-file JS
- TypeScript transpilation via `deno_ast`
- React + React Router v7 loaded into the snapshot
- SQLite integration in the Rust host

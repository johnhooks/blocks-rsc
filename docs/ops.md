# Ops: The Rust-JavaScript Bridge

Ops are the mechanism that connects JavaScript running in V8 to Rust functions. Every interaction between the two languages goes through an op. When JavaScript calls `Deno.core.ops.op_something()`, deno_core finds the Rust function decorated with `#[op2]` that has the matching name, handles all the type conversion, and calls it.

Deno itself is built entirely on ops. `Deno.readFile`, `fetch`, `console.log` -- they're all ops under the hood. Our render worker uses the same system.

## How ops work

### Defining an op in Rust

```rust
use deno_core::{op2, OpState};

#[op2(fast)]
pub fn op_log(#[string] msg: String) {
    println!("[js] {msg}");
}
```

The `#[op2]` proc macro generates all the V8 binding code: it creates a V8 function template, handles argument conversion from V8 types to Rust types, calls your function, and converts the return value back to a V8 type. Without it, you'd be writing raw V8 C++ bindings through `rusty_v8`.

### Calling an op from JavaScript

```javascript
const { op_log } = Deno.core.ops;
op_log("hello from JS");
```

All registered ops are available on the `Deno.core.ops` object. The names match exactly.

### Registering ops with the extension! macro

Ops must be registered via the `extension!` macro, which bundles ops and JavaScript files into a named extension:

```rust
use deno_core::extension;

extension!(
    blocks_ext,
    ops = [op_get_request, op_send_response, op_log, op_rpc_call],
);
```

The extension is then passed to the runtime:

```rust
let runtime = JsRuntime::new(RuntimeOptions {
    extensions: vec![blocks_ext::init()],
    ..Default::default()
});
```

For snapshot builds, the extension can also specify JavaScript entry points that are evaluated during snapshot creation:

```rust
extension!(
    blocks_ext,
    ops = [op_get_request, op_send_response, op_log, op_rpc_call],
    esm_entry_point = "ext:blocks_ext/js/bootstrap.js",
    esm = ["js/bootstrap.js"],
);
```

## Sync vs async ops

### Sync ops

Sync ops block JavaScript until they return. They're simple function calls.

```rust
#[op2]
#[serde]
pub fn op_get_request(state: &mut OpState) -> Result<RequestData, JsErrorBox> {
    state
        .try_borrow::<RequestData>()
        .cloned()
        .ok_or_else(|| JsErrorBox::generic("no request in op state"))
}
```

```javascript
const req = op_get_request(); // returns immediately
```

### Async ops

Async ops return a Promise to JavaScript. The Rust function is an `async fn`. The event loop drives the Rust future to completion and resolves the promise.

```rust
#[op2]
#[serde]
pub async fn op_rpc_call(
    state: Rc<RefCell<OpState>>,
    #[string] method: String,
    #[serde] params: serde_json::Value,
) -> Result<serde_json::Value, JsErrorBox> {
    let client = {
        let state = state.borrow();
        state.try_borrow::<RpcClient>()
            .ok_or_else(|| JsErrorBox::generic("no RPC client"))?
            .clone()
    };
    let response = client.call(method, params).await
        .map_err(|e| JsErrorBox::generic(e))?;
    Ok(response.result)
}
```

```javascript
// JS suspends here, event loop runs the Rust future,
// promise resolves when the RPC response comes back
const posts = await op_rpc_call("getRecentPosts", {});
```

Under the hood, `#[op2]` on an async function:
1. Creates a hidden `promise_id` argument
2. Eagerly polls the future on the first call
3. If the future is immediately ready, returns the result synchronously (no promise overhead)
4. If pending, registers it with deno_core's pending op system
5. The event loop (`run_event_loop`) polls pending ops and resolves promises via `__resolveOps`

### Async variants

By default, async ops are **eagerly polled** -- deno_core polls the future immediately on the first call, which is fastest when the result is often ready right away.

Two other modes exist for specific performance scenarios:

- `async(lazy)` -- Defers the first poll. May reduce submission latency but increases result latency. Use with benchmarking to verify it helps.
- `async(deferred)` -- Polls immediately but defers results to the next event loop tick. Rarely needed.

```rust
#[op2(async(lazy), fast)]
async fn op_something() -> Result<(), JsErrorBox> { ... }
```

## OpState: shared mutable state

`OpState` is a type-indexed bag of state shared between all ops in a runtime. You put values in and borrow them out by type.

```rust
// Put state in (usually during runtime creation)
runtime.op_state().borrow_mut().put(RequestData { ... });
runtime.op_state().borrow_mut().put(RpcClient::new(tx));

// Borrow state in a sync op
#[op2]
fn op_example(state: &mut OpState) {
    let request = state.borrow::<RequestData>();  // panics if missing
    let request = state.try_borrow::<RequestData>();  // returns Option
}

// Borrow state in an async op (must use Rc<RefCell<OpState>>)
#[op2]
async fn op_example(state: Rc<RefCell<OpState>>) {
    let data = {
        let state = state.borrow();
        state.borrow::<MyData>().clone()  // borrow briefly, clone, drop
    };
    // Now safe to .await -- the borrow is released
    do_async_work(data).await;
}
```

The pattern for async ops is important: borrow `OpState` briefly to extract what you need, drop the borrow, then do async work. If you hold the borrow across an `.await`, you'll get a runtime panic because the `RefCell` is still borrowed when the event loop tries to access state.

`OpState` derefs to `GothamState`, which provides:
- `put::<T>(value)` -- Store a value by type
- `borrow::<T>()` -- Get a reference (panics if not present)
- `try_borrow::<T>()` -- Get an `Option<&T>`
- `try_take::<T>()` -- Remove and return `Option<T>`
- `has::<T>()` -- Check if a type is stored

## Argument types

The `#[op2]` macro supports many argument types. Here are the ones relevant to us:

### Primitives

`bool`, `i8`, `u8`, `i16`, `u16`, `i32`, `u32`, `f32`, `f64` -- all work directly, with fastcall support.

For 64-bit integers: use `#[bigint] i64` (maps to JS BigInt) or `#[number] i64` (maps to JS Number, must fit in safe integer range).

### Strings

Rust strings are UTF-8, V8 strings are UTF-16 or Latin-1. A copy is always required.

```rust
#[op2]
fn op_example(#[string] path: String) { ... }

#[op2]
fn op_example(#[string] path: &str) { ... }  // stack-allocated if small

#[op2]
fn op_example(#[string] path: Cow<str>) { ... }  // borrowed in fastcall
```

For maximum speed with ASCII-only strings: `#[string(onebyte)] Cow<[u8]>` (throws TypeError if not Latin-1).

### Serde types

Any type implementing `Serialize`/`Deserialize` can be passed with `#[serde]`. This is the legacy approach but still works well for structured data:

```rust
#[derive(Serialize, Deserialize)]
struct RequestData {
    method: String,
    path: String,
}

#[op2]
#[serde]
fn op_get_request(state: &mut OpState) -> RequestData { ... }

#[op2]
fn op_send_response(state: &mut OpState, #[serde] response: ResponseData) { ... }
```

JS sees these as plain objects: `{ method: "GET", path: "/" }`.

### OpState access

- `&OpState` or `&mut OpState` -- For sync ops. Auto-injected, not counted as a JS argument.
- `Rc<RefCell<OpState>>` -- For async ops. Required because the borrow must be released before awaiting.

### Buffers

For binary data, several zero-copy options exist:

```rust
#[op2]
fn op_example(#[buffer] data: &[u8]) { ... }  // zero-copy Uint8Array

#[op2]
fn op_example(#[arraybuffer] data: &[u8]) { ... }  // zero-copy ArrayBuffer

#[op2]
fn op_example(#[buffer(copy)] data: Vec<u8>) { ... }  // safe copy
```

## Return types

### Primitives and strings

Same types as arguments, with `#[string]` or `#[serde]` attributes as needed:

```rust
#[op2]
#[string]
fn op_get_name() -> String { "blocks".into() }

#[op2]
#[serde]
fn op_get_config() -> Config { Config { ... } }
```

### Fallible ops (Result)

Return `Result<T, E>` where `E` implements `deno_error::JsErrorClass`. When the function returns `Err`, a JavaScript exception is thrown.

```rust
#[op2]
#[serde]
fn op_get_request(state: &mut OpState) -> Result<RequestData, JsErrorBox> {
    state.try_borrow::<RequestData>()
        .cloned()
        .ok_or_else(|| JsErrorBox::generic("no request"))
}
```

`JsErrorBox` provides factory methods for common error types:
- `JsErrorBox::generic(msg)` -- Generic Error
- `JsErrorBox::type_error(msg)` -- TypeError
- `JsErrorBox::range_error(msg)` -- RangeError

## Fastcalls

V8 has a "fast API" that bypasses the normal slow path for simple function calls. Ops that only use fastcall-compatible types (primitives, booleans, buffers) can use this for significantly better performance.

```rust
#[op2(fast)]  // required annotation for fastcall-compatible ops
pub fn op_log(#[string] msg: String) {
    println!("[js] {msg}");
}
```

If your op takes types that aren't fastcall-compatible, use `#[op2]` without `fast` (or explicitly `#[op2(nofast)]`). The macro will error if you use `fast` with incompatible types.

## Snapshots and ops

Ops must be registered in both the snapshot (build.rs) and the runtime. This means op definitions are duplicated:

**build.rs** (snapshot creation):
```rust
// Stub implementation -- never called during snapshot creation
#[op2]
#[serde]
pub async fn op_rpc_call(
    _state: Rc<RefCell<OpState>>,
    #[string] _method: String,
    #[serde] _params: serde_json::Value,
) -> Result<serde_json::Value, JsErrorBox> {
    unreachable!("not called during snapshot creation")
}

extension!(
    blocks_ext,
    ops = [op_get_request, op_send_response, op_log, op_rpc_call],
    esm_entry_point = "ext:blocks_ext/js/bootstrap.js",
    esm = ["js/bootstrap.js"],
);
```

**src/ops.rs** (runtime):
```rust
// Real implementation
#[op2]
#[serde]
pub async fn op_rpc_call(
    state: Rc<RefCell<OpState>>,
    #[string] method: String,
    #[serde] params: serde_json::Value,
) -> Result<serde_json::Value, JsErrorBox> {
    let client = { ... };
    client.call(method, params).await ...
}
```

The snapshot captures the op table (names and indices), so both sides must register the same ops in the same order. The Rust implementations can differ -- the snapshot only cares about the JS-side registration.

## Our ops

| Op | Sync/Async | Purpose |
|----|------------|---------|
| `op_get_request` | sync | JS reads the incoming HTTP request from OpState |
| `op_send_response` | sync | JS writes the HTTP response into OpState |
| `op_log` | sync (fast) | JS prints a message to stdout |
| `op_rpc_call` | async | JS sends an RPC to the main process and awaits the result |

The request/response flow:

```
HTTP request arrives (Axum)
    |
    v
Rust extracts method, path, query, headers into RequestData
    |
    v
RequestData stored in OpState, fresh V8 isolate created
    |
    v
handler.js runs:
    op_get_request()  -->  reads RequestData from OpState
    await op_rpc_call("getRecentPosts", {})  -->  RPC to main process
    op_send_response({status: 200, ...})  -->  stores ResponseData in OpState
    |
    v
Rust extracts ResponseData from OpState
    |
    v
HTTP response sent (Axum)
```

## Further reading

- [Roll your own JavaScript runtime](https://deno.com/blog/roll-your-own-javascript-runtime) -- Official tutorial on building a runtime with deno_core and ops
- [Roll your own JavaScript runtime, pt. 2](https://deno.com/blog/roll-your-own-javascript-runtime-pt2) -- Adding fetch and TypeScript support
- [Roll your own JavaScript runtime, pt. 3](https://deno.com/blog/roll-your-own-javascript-runtime-pt3) -- Snapshots for faster startup
- [deno_core repository](https://github.com/denoland/deno_core) (merged into [denoland/deno](https://github.com/denoland/deno))
- [op2 README](https://github.com/denoland/deno/blob/main/libs/ops/op2/README.md) -- Complete reference for the #[op2] macro
- [Valid argument types](https://github.com/denoland/deno/blob/main/libs/ops/op2/valid_args.md) -- Full table of supported parameter types
- [Valid return types](https://github.com/denoland/deno/blob/main/libs/ops/op2/valid_retvals.md) -- Full table of supported return types

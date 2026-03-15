use std::cell::RefCell;
use std::rc::Rc;

use blocks_server::ops::{RequestData, ResponseData};
use blocks_server::rpc::{RpcClient, RpcResponse};
use deno_core::{extension, op2, JsRuntime, OpState, RuntimeOptions};
use deno_error::JsErrorBox;

/// Create a mock RPC client that responds to each call with values from the
/// provided iterator. Runs the RPC handler on a background task.
fn mock_rpc_client(responses: Vec<serde_json::Value>) -> RpcClient {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<blocks_server::rpc::RpcCall>(16);
    tokio::spawn(async move {
        let mut iter = responses.into_iter();
        while let Some((_req, reply)) = rx.recv().await {
            let result = iter.next().unwrap_or(serde_json::Value::Null);
            let _ = reply.send(Ok(RpcResponse { result }));
        }
    });
    RpcClient::new(tx)
}

fn mock_rpc_client_with_error(error_msg: &str) -> RpcClient {
    let error_msg = error_msg.to_string();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<blocks_server::rpc::RpcCall>(16);
    tokio::spawn(async move {
        while let Some((_req, reply)) = rx.recv().await {
            let _ = reply.send(Err(error_msg.clone()));
        }
    });
    RpcClient::new(tx)
}

// -- Op definitions for test runtime -----------------------------------------

#[op2]
#[serde]
fn op_get_request(state: &mut OpState) -> Result<RequestData, JsErrorBox> {
    state
        .try_borrow::<RequestData>()
        .cloned()
        .ok_or_else(|| JsErrorBox::generic("no request in op state"))
}

#[op2]
fn op_send_response(state: &mut OpState, #[serde] response: ResponseData) {
    state.put(response);
}

#[op2]
#[serde]
async fn op_rpc_call(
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

fn create_test_runtime(request: RequestData, rpc_client: RpcClient) -> JsRuntime {
    extension!(
        test_ext,
        ops = [op_get_request, op_send_response, op_rpc_call],
    );

    let runtime = JsRuntime::new(RuntimeOptions {
        extensions: vec![test_ext::init()],
        ..Default::default()
    });

    runtime.op_state().borrow_mut().put(request);
    runtime.op_state().borrow_mut().put(rpc_client);
    runtime
}

fn create_bare_runtime() -> JsRuntime {
    extension!(
        test_ext,
        ops = [op_get_request, op_send_response, op_rpc_call],
    );

    JsRuntime::new(RuntimeOptions {
        extensions: vec![test_ext::init()],
        ..Default::default()
    })
}

fn test_request(path: &str) -> RequestData {
    RequestData {
        method: "GET".into(),
        path: path.into(),
        query: None,
        headers: vec![],
    }
}

// -- Sync op tests -----------------------------------------------------------

#[tokio::test]
async fn sync_op_get_request() {
    let rpc = mock_rpc_client(vec![]);
    let mut rt = create_test_runtime(test_request("/test"), rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_get_request } = Deno.core.ops;
        const req = op_get_request();
        if (req.path !== "/test") throw new Error("wrong path: " + req.path);
        if (req.method !== "GET") throw new Error("wrong method: " + req.method);
        "#,
    )
    .unwrap();
}

#[tokio::test]
async fn sync_op_send_response() {
    let rpc = mock_rpc_client(vec![]);
    let mut rt = create_test_runtime(test_request("/"), rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_send_response } = Deno.core.ops;
        op_send_response({
            status: 201,
            headers: [["x-test", "yes"]],
            body: "created",
        });
        "#,
    )
    .unwrap();

    let response = rt.op_state().borrow_mut().try_take::<ResponseData>();
    let response = response.expect("response should exist");
    assert_eq!(response.status, 201);
    assert_eq!(response.body, "created");
    assert_eq!(response.headers, vec![("x-test".into(), "yes".into())]);
}

#[tokio::test]
async fn request_headers_round_trip() {
    let request = RequestData {
        method: "POST".into(),
        path: "/api/blocks".into(),
        query: Some("draft=true".into()),
        headers: vec![
            ("content-type".into(), "application/json".into()),
            ("authorization".into(), "Bearer tok123".into()),
        ],
    };
    let rpc = mock_rpc_client(vec![]);
    let mut rt = create_test_runtime(request, rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_get_request } = Deno.core.ops;
        const req = op_get_request();
        if (req.method !== "POST") throw new Error("method");
        if (req.path !== "/api/blocks") throw new Error("path");
        if (req.query !== "draft=true") throw new Error("query: " + req.query);
        if (req.headers.length !== 2) throw new Error("headers length");
        if (req.headers[0][0] !== "content-type") throw new Error("header key");
        if (req.headers[1][1] !== "Bearer tok123") throw new Error("auth header");
        "#,
    )
    .unwrap();
}

// -- Async op tests ----------------------------------------------------------

#[tokio::test]
async fn async_op_rpc_call() {
    let rpc = mock_rpc_client(vec![serde_json::json!({"id": 1, "title": "Hello"})]);
    let mut rt = create_test_runtime(test_request("/"), rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_rpc_call, op_send_response } = Deno.core.ops;
        (async () => {
            const result = await op_rpc_call("getPost", { slug: "hello" });
            op_send_response({
                status: 200,
                headers: [],
                body: JSON.stringify(result),
            });
        })();
        "#,
    )
    .unwrap();

    rt.run_event_loop(Default::default()).await.unwrap();

    let response = rt
        .op_state()
        .borrow_mut()
        .try_take::<ResponseData>()
        .expect("response should exist");
    assert_eq!(response.status, 200);

    let body: serde_json::Value = serde_json::from_str(&response.body).unwrap();
    assert_eq!(body["id"], 1);
    assert_eq!(body["title"], "Hello");
}

#[tokio::test]
async fn async_op_rpc_error_propagates() {
    let rpc = mock_rpc_client_with_error("database connection failed");
    let mut rt = create_test_runtime(test_request("/"), rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_rpc_call, op_send_response } = Deno.core.ops;
        (async () => {
            try {
                await op_rpc_call("getPost", {});
                op_send_response({ status: 200, headers: [], body: "should not reach" });
            } catch (e) {
                op_send_response({ status: 500, headers: [], body: e.message });
            }
        })();
        "#,
    )
    .unwrap();

    rt.run_event_loop(Default::default()).await.unwrap();

    let response = rt
        .op_state()
        .borrow_mut()
        .try_take::<ResponseData>()
        .expect("response should exist");
    assert_eq!(response.status, 500);
    assert!(
        response.body.contains("database connection failed"),
        "error message should propagate: {}",
        response.body
    );
}

#[tokio::test]
async fn multiple_concurrent_async_ops() {
    let rpc = mock_rpc_client(vec![
        serde_json::json!("first"),
        serde_json::json!("second"),
        serde_json::json!("third"),
    ]);
    let mut rt = create_test_runtime(test_request("/"), rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_rpc_call, op_send_response } = Deno.core.ops;
        (async () => {
            const [a, b, c] = await Promise.all([
                op_rpc_call("a", {}),
                op_rpc_call("b", {}),
                op_rpc_call("c", {}),
            ]);
            op_send_response({
                status: 200,
                headers: [],
                body: [a, b, c].join(","),
            });
        })();
        "#,
    )
    .unwrap();

    rt.run_event_loop(Default::default()).await.unwrap();

    let response = rt
        .op_state()
        .borrow_mut()
        .try_take::<ResponseData>()
        .expect("response should exist");
    assert_eq!(response.status, 200);
    assert_eq!(response.body, "first,second,third");
}

// -- Error handling tests ----------------------------------------------------

#[tokio::test]
async fn op_get_request_without_state_returns_js_error() {
    let mut rt = create_bare_runtime();

    let result = rt.execute_script(
        "test.js",
        r#"
        const { op_get_request } = Deno.core.ops;
        try {
            op_get_request();
            throw new Error("should have thrown");
        } catch (e) {
            if (!e.message.includes("no request")) {
                throw new Error("unexpected error: " + e.message);
            }
        }
        "#,
    );
    assert!(result.is_ok(), "should catch the error in JS");
}

#[tokio::test]
async fn op_rpc_call_without_client_returns_js_error() {
    let mut rt = create_bare_runtime();

    rt.execute_script(
        "test.js",
        r#"
        const { op_rpc_call, op_send_response } = Deno.core.ops;
        (async () => {
            try {
                await op_rpc_call("test", {});
                op_send_response({ status: 200, headers: [], body: "should not reach" });
            } catch (e) {
                op_send_response({ status: 500, headers: [], body: e.message });
            }
        })();
        "#,
    )
    .unwrap();

    rt.run_event_loop(Default::default()).await.unwrap();

    let response = rt
        .op_state()
        .borrow_mut()
        .try_take::<ResponseData>()
        .expect("response should exist");
    assert_eq!(response.status, 500);
    assert!(
        response.body.contains("no RPC client"),
        "error: {}",
        response.body
    );
}

#[tokio::test]
async fn rpc_channel_closed_returns_js_error() {
    // Create an RPC client whose channel is immediately closed.
    let (tx, rx) = tokio::sync::mpsc::channel::<blocks_server::rpc::RpcCall>(1);
    drop(rx); // Close the receiving end.
    let rpc = RpcClient::new(tx);

    let mut rt = create_test_runtime(test_request("/"), rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_rpc_call, op_send_response } = Deno.core.ops;
        (async () => {
            try {
                await op_rpc_call("test", {});
                op_send_response({ status: 200, headers: [], body: "should not reach" });
            } catch (e) {
                op_send_response({ status: 500, headers: [], body: e.message });
            }
        })();
        "#,
    )
    .unwrap();

    rt.run_event_loop(Default::default()).await.unwrap();

    let response = rt
        .op_state()
        .borrow_mut()
        .try_take::<ResponseData>()
        .expect("response should exist");
    assert_eq!(response.status, 500);
    assert!(
        response.body.contains("RPC channel closed"),
        "error: {}",
        response.body
    );
}

// -- Async pattern tests -----------------------------------------------------
// These test the promise/event loop patterns we'll use in RSC rendering:
// sequential data fetching, parallel fetching, dependent fetches, and
// mixed parallel+sequential flows.

#[tokio::test]
async fn sequential_awaits() {
    // get post -> use post.author_id to get author
    let rpc = mock_rpc_client(vec![
        serde_json::json!({"id": 1, "title": "Hello", "author_id": 42}),
        serde_json::json!({"id": 42, "name": "John"}),
    ]);
    let mut rt = create_test_runtime(test_request("/"), rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_rpc_call, op_send_response } = Deno.core.ops;
        (async () => {
            const post = await op_rpc_call("getPost", { slug: "hello" });
            const author = await op_rpc_call("getUser", { id: post.author_id });
            op_send_response({
                status: 200,
                headers: [],
                body: JSON.stringify({ post: post.title, author: author.name }),
            });
        })();
        "#,
    )
    .unwrap();

    rt.run_event_loop(Default::default()).await.unwrap();

    let response = rt
        .op_state()
        .borrow_mut()
        .try_take::<ResponseData>()
        .expect("response should exist");
    assert_eq!(response.status, 200);
    let body: serde_json::Value = serde_json::from_str(&response.body).unwrap();
    assert_eq!(body["post"], "Hello");
    assert_eq!(body["author"], "John");
}

#[tokio::test]
async fn parallel_then_sequential() {
    // Fetch post and sidebar in parallel, then use post result to fetch blocks.
    let rpc = mock_rpc_client(vec![
        serde_json::json!({"id": 1, "title": "Post"}),
        serde_json::json!({"recent": ["a", "b"]}),
        serde_json::json!([{"type": "paragraph", "text": "Hello"}]),
    ]);
    let mut rt = create_test_runtime(test_request("/"), rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_rpc_call, op_send_response } = Deno.core.ops;
        (async () => {
            // Phase 1: parallel fetch
            const [post, sidebar] = await Promise.all([
                op_rpc_call("getPost", {}),
                op_rpc_call("getSidebar", {}),
            ]);

            // Phase 2: sequential fetch using phase 1 result
            const blocks = await op_rpc_call("getBlocks", { post_id: post.id });

            op_send_response({
                status: 200,
                headers: [],
                body: JSON.stringify({
                    title: post.title,
                    sidebar_count: sidebar.recent.length,
                    block_count: blocks.length,
                }),
            });
        })();
        "#,
    )
    .unwrap();

    rt.run_event_loop(Default::default()).await.unwrap();

    let response = rt
        .op_state()
        .borrow_mut()
        .try_take::<ResponseData>()
        .expect("response should exist");
    assert_eq!(response.status, 200);
    let body: serde_json::Value = serde_json::from_str(&response.body).unwrap();
    assert_eq!(body["title"], "Post");
    assert_eq!(body["sidebar_count"], 2);
    assert_eq!(body["block_count"], 1);
}

#[tokio::test]
async fn promise_chain_with_then() {
    // .then()/.catch() chains instead of await — ensures microtask
    // resolution works through the event loop.
    let rpc = mock_rpc_client(vec![
        serde_json::json!({"value": 10}),
        serde_json::json!({"value": 20}),
    ]);
    let mut rt = create_test_runtime(test_request("/"), rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_rpc_call, op_send_response } = Deno.core.ops;
        op_rpc_call("first", {})
            .then(a => op_rpc_call("second", { prev: a.value }))
            .then(b => {
                op_send_response({
                    status: 200,
                    headers: [],
                    body: String(b.value),
                });
            })
            .catch(e => {
                op_send_response({ status: 500, headers: [], body: e.message });
            });
        "#,
    )
    .unwrap();

    rt.run_event_loop(Default::default()).await.unwrap();

    let response = rt
        .op_state()
        .borrow_mut()
        .try_take::<ResponseData>()
        .expect("response should exist");
    assert_eq!(response.status, 200);
    assert_eq!(response.body, "20");
}

#[tokio::test]
async fn error_in_promise_chain_caught() {
    // Error mid-chain should be caught by .catch()
    let rpc = mock_rpc_client(vec![
        serde_json::json!({"value": 10}),
    ]);
    // Second call will return null (iterator exhausted), causing
    // the .then handler to throw when accessing .value
    let mut rt = create_test_runtime(test_request("/"), rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_rpc_call, op_send_response } = Deno.core.ops;
        op_rpc_call("first", {})
            .then(a => op_rpc_call("second", {}))
            .then(b => {
                // b is null, b.no_such_prop won't throw but
                // let's explicitly check
                if (b === null) throw new Error("second call returned null");
                op_send_response({ status: 200, headers: [], body: "ok" });
            })
            .catch(e => {
                op_send_response({ status: 500, headers: [], body: e.message });
            });
        "#,
    )
    .unwrap();

    rt.run_event_loop(Default::default()).await.unwrap();

    let response = rt
        .op_state()
        .borrow_mut()
        .try_take::<ResponseData>()
        .expect("response should exist");
    assert_eq!(response.status, 500);
    assert!(response.body.contains("null"), "error: {}", response.body);
}

#[tokio::test]
async fn nested_parallel_fetches() {
    // Simulate rendering a page with multiple independent component trees,
    // each doing their own parallel data fetching.
    let rpc = mock_rpc_client(vec![
        // Component A's fetches
        serde_json::json!("header-data"),
        serde_json::json!("nav-data"),
        // Component B's fetches
        serde_json::json!("post-data"),
        serde_json::json!("comments-data"),
        serde_json::json!("related-data"),
    ]);
    let mut rt = create_test_runtime(test_request("/"), rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_rpc_call, op_send_response } = Deno.core.ops;
        (async () => {
            // Two component trees fetching in parallel
            const [componentA, componentB] = await Promise.all([
                // Component A: parallel header + nav
                Promise.all([
                    op_rpc_call("getHeader", {}),
                    op_rpc_call("getNav", {}),
                ]),
                // Component B: parallel post + comments + related
                Promise.all([
                    op_rpc_call("getPost", {}),
                    op_rpc_call("getComments", {}),
                    op_rpc_call("getRelated", {}),
                ]),
            ]);

            const results = [...componentA, ...componentB];
            op_send_response({
                status: 200,
                headers: [],
                body: results.join(","),
            });
        })();
        "#,
    )
    .unwrap();

    rt.run_event_loop(Default::default()).await.unwrap();

    let response = rt
        .op_state()
        .borrow_mut()
        .try_take::<ResponseData>()
        .expect("response should exist");
    assert_eq!(response.status, 200);
    assert_eq!(
        response.body,
        "header-data,nav-data,post-data,comments-data,related-data"
    );
}

#[tokio::test]
async fn promise_race() {
    // Promise.race — first to resolve wins. Both should resolve but
    // we only get the first one's value.
    let rpc = mock_rpc_client(vec![
        serde_json::json!("winner"),
        serde_json::json!("loser"),
    ]);
    let mut rt = create_test_runtime(test_request("/"), rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_rpc_call, op_send_response } = Deno.core.ops;
        (async () => {
            const result = await Promise.race([
                op_rpc_call("fast", {}),
                op_rpc_call("slow", {}),
            ]);
            op_send_response({
                status: 200,
                headers: [],
                body: String(result),
            });
        })();
        "#,
    )
    .unwrap();

    rt.run_event_loop(Default::default()).await.unwrap();

    let response = rt
        .op_state()
        .borrow_mut()
        .try_take::<ResponseData>()
        .expect("response should exist");
    assert_eq!(response.status, 200);
    assert_eq!(response.body, "winner");
}

#[tokio::test]
async fn many_parallel_ops() {
    // Stress test: 20 concurrent async ops all resolving through the event loop.
    let responses: Vec<serde_json::Value> = (0..20)
        .map(|i| serde_json::json!(i))
        .collect();
    let rpc = mock_rpc_client(responses);
    let mut rt = create_test_runtime(test_request("/"), rpc);

    rt.execute_script(
        "test.js",
        r#"
        const { op_rpc_call, op_send_response } = Deno.core.ops;
        (async () => {
            const promises = [];
            for (let i = 0; i < 20; i++) {
                promises.push(op_rpc_call("fetch_" + i, {}));
            }
            const results = await Promise.all(promises);
            op_send_response({
                status: 200,
                headers: [],
                body: results.join(","),
            });
        })();
        "#,
    )
    .unwrap();

    rt.run_event_loop(Default::default()).await.unwrap();

    let response = rt
        .op_state()
        .borrow_mut()
        .try_take::<ResponseData>()
        .expect("response should exist");
    assert_eq!(response.status, 200);
    let expected: String = (0..20)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(response.body, expected);
}

// -- Module evaluation tests -------------------------------------------------

#[tokio::test]
async fn js_syntax_error_returns_error() {
    let rpc = mock_rpc_client(vec![]);
    let mut rt = create_test_runtime(test_request("/"), rpc);

    let result = rt.execute_script("test.js", "this is not valid javascript {{{");
    assert!(result.is_err());
}

#[tokio::test]
async fn js_runtime_error_returns_error() {
    let rpc = mock_rpc_client(vec![]);
    let mut rt = create_test_runtime(test_request("/"), rpc);

    let result = rt.execute_script("test.js", "throw new Error('boom')");
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(err.contains("boom"), "error: {err}");
}

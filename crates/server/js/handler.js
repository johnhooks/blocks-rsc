const { op_get_request, op_send_response, op_rpc_call, op_log } =
  Deno.core.ops;

try {
  const req = op_get_request();

  if (req.path === "/") {
    const posts = await op_rpc_call("getRecentPosts", {});

    const postList = posts
      .map((p) => `<li><a href="/${p.slug}">${p.title}</a></li>`)
      .join("");

    op_send_response({
      status: 200,
      headers: [["content-type", "text/html; charset=utf-8"]],
      body: `<h1>Blocks RSC</h1><ul>${postList}</ul>`,
    });
  } else {
    op_send_response({
      status: 404,
      headers: [["content-type", "text/html; charset=utf-8"]],
      body: "<h1>404</h1><p>Not found.</p>",
    });
  }
} catch (e) {
  op_log(`Handler error: ${e.message}`);
  op_send_response({
    status: 500,
    headers: [["content-type", "text/html; charset=utf-8"]],
    body: "<h1>500</h1><p>Internal server error.</p>",
  });
}

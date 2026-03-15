# Architecture

**Date**: 2026-03-14
**Status**: Accepted

## Two-Process Model

```
Main Process (Deno)                     Render Worker (Deno Worker)
─────────────────────                   ──────────────────────────
HTTP server                             React Router v7 (full stack)
SQLite database                           ├── Route matching
REST API handlers                         ├── Loaders (call RPC for data)
Auth / sessions / CSRF                    ├── React Server Components
Options cache                             ├── Theme block templates
                                          ├── Plugin block components
                                          └── Flight streaming
Request ──→ forward to worker ─────→
         ←── stream response ←──────  renderToReadableStream()
Pipe to browser
```

### Main Process

Owns all state and side effects:

- **HTTP server** — receives all requests. Page requests forwarded to render worker. REST API and static assets handled directly.
- **SQLite** — single-file database. Modern WordPress table structure (posts, terms, users, options, etc.).
- **REST API** — JSON endpoints for content management. The only write path.
- **Auth** — JWT sessions, bcrypt passwords, capabilities.
- **Options cache** — autoloaded options in memory, notoptions cache, three-layer lookup.
- **RPC handler** — responds to render worker data requests.

### Render Worker

React Router v7 runs entirely in the worker. It owns routing, data loading, and RSC rendering. From React Router's perspective, it's a normal app — loaders are async functions that return data. It doesn't know the data comes through RPC.

```typescript
// Normal React Router route — loaders call RPC
export async function loader({ params }: Route.LoaderArgs) {
  const post = await rpc.getPostBySlug(params.slug)
  const comments = await rpc.getComments(post.id)
  return { post, comments }
}

export default function SinglePost({ loaderData }: Route.ComponentProps) {
  const { post, comments } = loaderData
  return (
    <article>
      <PostTitle post={post} />
      <BlockRenderer blocks={post.blocks} />
      <Comments comments={comments} />
    </article>
  )
}
```

The worker runs with restricted Deno permissions — no filesystem, no unrestricted network. RPC is the only data path.

## RPC Interface

Read-only. The render path never writes. Mutations go through the REST API.

```typescript
interface RenderRPC {
  // Content
  getPost(id: number): Promise<Post>
  getPostBySlug(slug: string): Promise<Post>
  getPosts(query: QueryParams): Promise<Post[]>
  getComments(postId: number): Promise<Comment[]>

  // Taxonomy
  getTerms(taxonomy: string): Promise<Term[]>
  getPostTerms(postId: number, taxonomy: string): Promise<Term[]>

  // Site
  getOption(name: string): Promise<string>
  getSiteConfig(): Promise<SiteConfig>

  // Theme
  getTemplatePart(slug: string): Promise<string>
  getThemeConfig(): Promise<ThemeConfig>

  // Plugins
  getPluginData(pluginId: string, key: string): Promise<any>
}
```

## Rendering Pipeline

1. HTTP request arrives at main process
2. Main process forwards page requests to render worker
3. React Router matches route in the worker
4. Loader runs — calls RPC to get data from main process
5. Server Components render blocks to HTML/Flight payload
6. `renderToReadableStream()` produces streaming output
7. Worker streams chunks back to main process via `postMessage`
8. Main process pipes stream directly to the browser

Static content (most of a blog) ships zero JavaScript to the client. Interactive elements (comment forms, etc.) hydrate selectively as Client Components.

## Worker Lifecycle

- Main process spawns render worker on startup
- Route config changes require worker restart (not main process restart)
- Main process stays up during worker restarts — REST API, auth, database unaffected
- Hot swap possible: start new worker, drain old, kill old — zero downtime

## Scaling (Future)

Worker pool for concurrent rendering under load. Same architecture, multiple worker instances. Main process load-balances across them. See `research/worker-block-renderer.md` for worker pool design details.

Optional Rust API layer for high-traffic deployments — Rust handles API routes and proxies rendering to Deno workers. See `research/rust-idea.md`. This is an optimization path, not part of the core architecture.

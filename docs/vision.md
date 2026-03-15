# Vision

## What This Is

A blog engine that takes the best ideas from WordPress's 20-year evolution and rebuilds them on modern foundations: Rust for the server, V8 isolates for rendering, React Server Components for the view layer, and SQLite for storage. Ships as a single binary.

## The Architecture in One Sentence

Cloudflare Workers, but for individual site owners — running on your own hardware.

## Why That Matters

Cloudflare Workers proved an architecture: every request gets a fresh V8 isolate, code runs in a sandbox, and the platform handles everything outside the sandbox (storage, routing, networking). It's fast, safe, and impossible to corrupt state between requests. But it only exists in Cloudflare's cloud.

We bring that architecture to a single-server blog:

- **Fresh isolate per request** — no state leaks between requests, no memory bloat over time
- **V8 snapshots** — isolate startup is ~1-5ms, not seconds. Pre-compiled at build time.
- **Sandboxed rendering** — the JS environment has no filesystem, no network, no timers. It can only call the ops we explicitly provide. A misbehaving theme or component can't read `/etc/passwd` or phone home.
- **Plugin isolation** — plugins run in their own permission tier. A syndication plugin gets network access to specific hosts. A theme gets read access to its own directory. Nothing more. Same idea as Deno's permission model, enforced at the V8 boundary.

All of this runs on your own machine. One binary, one SQLite database, no cloud dependency.

## The WordPress Connection

WordPress started as a blogging tool and became a page builder. Gutenberg optimized for code-free web design and sacrificed the writing experience. The block editor is fascinating architecture but it solves the wrong problem for a blog.

This project asks: what if WordPress had stayed true to blogging but got 20 years of engineering improvements?

We keep:
- **The content model** — posts, pages, taxonomies, options. The bones are good.
- **The block concept** — structured content as a tree of typed blocks. Gutenberg got this right.
- **The plugin/theme architecture** — extensibility is WordPress's superpower.

We change:
- **Block storage** — JSON, not HTML comment delimiters. Blocks are data, not markup.
- **Rendering** — React Server Components, not PHP template tags. Components hydrate on the client.
- **Themes** — inert HTML + CSS + React components. Not PHP files with global function calls.
- **The runtime** — Rust + V8 instead of PHP + Apache. Sandboxed, fast, single binary.
- **Plugins** — run in isolated V8 contexts with explicit permissions, not `require()` with full server access.

## Single Binary

The deployment story is `scp` and `./blocks-server`.

Since the Rust binary embeds V8 (via deno_core) and SQLite, there are no runtime dependencies. Vite builds the JS at development time. `cargo build` snapshots the server bundle and embeds client assets as static files. The result is one binary that contains:

- The HTTP server (Axum)
- The V8 runtime (deno_core)
- The pre-compiled server JS (V8 snapshot)
- The client JS chunks (embedded static assets)
- The database engine (SQLite)

No "install Node, install Deno, npm install, run migrations, configure nginx." Just run it.

## Build Pipeline

```
Development:
  You write React components, routes, themes, plugins in TypeScript.
  Deno is the JS toolchain (runs Vite, resolves npm packages, transpiles TS).

Build:
  deno run vite build
    → server-bundle.js   (self-contained, no imports)
    → client/*.js         (browser chunks, hashed filenames)
    → manifest.json       (maps components to chunks)

  cargo build
    → build.rs snapshots server-bundle.js into binary
    → embeds client chunks as static assets
    → links SQLite
    → produces single binary

Production:
  ./blocks-server
    → Axum listens on :3000
    → Routes requests to V8 isolates (from snapshot)
    → Serves client chunks as static files
    → Reads/writes SQLite database
```

## Two Isolation Tiers

**Rendering (deny-all sandbox)**
Page rendering runs in a V8 isolate with zero permissions. It receives structured data (post content, theme config) through ops and returns HTML. It cannot touch the filesystem, network, or database directly. If a theme component has a bug or is malicious, the blast radius is one request's HTML output.

**Plugins (configurable permissions)**
Plugins run in V8 isolates with explicit permission grants via deno_runtime's permission system:
- A backup plugin gets filesystem write access to `/var/backups/`
- A webmention plugin gets network access to specific hosts
- A search indexer gets database read access
- A theme gets read access to its own asset directory

No plugin gets permissions it didn't ask for and the site owner didn't approve. This is the WordPress plugin security problem, solved at the architecture level.

## Shared Hosting (Speculative)

An interesting possibility that falls out of the worker architecture: shared hosting with pooled V8 workers.

In traditional shared WordPress hosting, each site keeps PHP and its plugins loaded in memory whether it has traffic or not. The isolate-per-request model could change that equation. Since isolates are created from snapshots and disposed after each request, worker threads aren't tied to any particular site. In theory, a pool of workers could serve many sites — load site A's snapshot for one request, site B's for the next, with V8's isolate boundary preventing cross-site contamination.

```
Hypothetical shared host:

  Lightweight process per site  → HTTP + SQLite, small idle footprint
  Shared V8 worker pool         → workers serve whichever site needs them
  Per-site snapshots             → each site's code pre-compiled
  Idle sites                     → cost nearly nothing between requests
```

This is the same multi-tenancy model that makes Cloudflare Workers work, applied to self-hosted infrastructure. There's a lot of complexity hiding in the details — snapshot management, resource limits, fair scheduling, monitoring — but the architectural foundation seems sound. If there's interest, it could be explored. Worth noting as a possibility that the architecture doesn't preclude.

## Technology Stack

| Layer | Technology | Why |
|-------|-----------|-----|
| HTTP server | Axum (Rust) | Async, fast, type-safe routing |
| JS runtime | deno_core (V8) | In-process isolates, snapshots, sandboxing |
| Rendering | React Server Components | Streaming HTML, component hydration |
| Routing | React Router v7 | Server-side route matching, RSC integration |
| Build tool | Vite (via Deno) | Fast builds, RSC plugin ecosystem |
| Database | SQLite | Single-file, embedded, no server to manage |
| Plugin isolation | deno_runtime | Deno's permission system for plugin sandboxing |
| JS toolchain | Deno CLI | npm compat, TypeScript, no node_modules |

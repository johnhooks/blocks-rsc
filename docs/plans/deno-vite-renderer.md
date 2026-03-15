# Phase 2b: Deno Workspace + Vite Bundle in Renderer

## Context

Phase 2a switches the V8 isolate from `deno_core::JsRuntime` to `deno_runtime::MainWorker`, giving us ES module loading, web APIs, and the permission system. This phase builds on that: set up a Deno workspace, create a minimal React app, bundle it with Vite, and load that bundle into the MainWorker.

The goal: React's `renderToString` produces HTML inside our V8 isolate, from a Vite-built ESM bundle.

## What We're Building

```
deno task build
  → crates/server/js/dist/server-bundle.js   (self-contained ESM)

cargo build && cargo run
  → MainWorker loads server-bundle.js as ES module
  → React renderToString() produces HTML
  → Axum serves it
```

## Project Structure (After)

```
~/Projects/blocks-rsc/
├── Cargo.toml                 # Rust workspace root
├── deno.json                  # Deno workspace root (NEW)
├── crates/
│   └── server/
│       ├── Cargo.toml
│       ├── build.rs
│       ├── src/
│       │   ├── main.rs
│       │   ├── runtime.rs     # MainWorker creation (from Phase 2a)
│       │   ├── ops.rs
│       │   └── worker.rs
│       └── js/
│           ├── handler.js     # Phase 1 handler (kept as reference)
│           └── dist/          # Vite output (gitignored)
│               └── server-bundle.js
├── app/                       # React app (NEW)
│   ├── deno.json              # Deno workspace member
│   ├── vite.config.mts
│   ├── server-entry.tsx       # Server entry point
│   └── components/
│       └── App.tsx
└── docs/
```

## Deno Workspace

### Root `deno.json`

```json
{
  "workspace": ["./app"],
  "compilerOptions": {
    "jsx": "react-jsx",
    "jsxImportSource": "react"
  }
}
```

The workspace root sits alongside `Cargo.toml`. They don't conflict — Cargo manages Rust, Deno manages JS/TS.

### App member `app/deno.json`

```json
{
  "name": "@blocks/app",
  "version": "0.1.0",
  "imports": {
    "react": "npm:react@^19",
    "react-dom": "npm:react-dom@^19"
  },
  "tasks": {
    "build": "deno run -A npm:vite build",
    "dev": "deno run -A npm:vite build --watch"
  }
}
```

React 19 for RSC support. Deno resolves npm packages without `node_modules` by default.

## Vite Configuration

### `app/vite.config.mts`

```typescript
import { defineConfig } from "npm:vite";
import react from "npm:@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  build: {
    ssr: "server-entry.tsx",
    outDir: "../crates/server/js/dist",
    rollupOptions: {
      output: {
        entryFileNames: "server-bundle.js",
      },
    },
    minify: false,
  },
  ssr: {
    // Bundle everything — no external imports in output
    noExternal: true,
  },
  define: {
    "process.env.NODE_ENV": JSON.stringify("production"),
  },
});
```

Key decisions:

- **`ssr: "server-entry.tsx"`** — Vite's SSR build mode. Outputs a single ESM file with all dependencies inlined.
- **`noExternal: true`** — bundles React and ReactDOM into the output. The MainWorker doesn't have `node_modules` to resolve from.
- **`process.env.NODE_ENV`** — React checks this at build time. Define it so Vite replaces it at compile time.
- **Output is ESM** — default for Vite SSR. MainWorker loads it as an ES module via `execute_main_module()`. No IIFE hack needed.
- **`.mts` extension** — Deno requires this for TypeScript config files that use npm imports.

## Server Entry Point

### `app/server-entry.tsx`

```tsx
import { renderToString } from "react-dom/server";
import { App } from "./components/App.tsx";

const { op_get_request, op_send_response } = Deno.core.ops;

const req = op_get_request();

let html: string;
let status = 200;

if (req.path === "/") {
  html = renderToString(<App />);
} else {
  html = renderToString(<h1>404</h1>);
  status = 404;
}

const doc = `<!DOCTYPE html>
<html>
<head><meta charset="utf-8"><title>Diamond</title></head>
<body>${html}</body>
</html>`;

op_send_response({
  status,
  headers: [["content-type", "text/html; charset=utf-8"]],
  body: doc,
});
```

This is a module that executes top-to-bottom when loaded. No `handleRequest()` wrapper needed — `execute_main_module()` runs it, ops are already registered.

### `app/components/App.tsx`

```tsx
export function App() {
  return (
    <main>
      <h1>Diamond</h1>
      <p>It works.</p>
    </main>
  );
}
```

Same output as Phase 1. The difference is it's React-rendered.

## Module Loader Consideration

The Vite SSR bundle is self-contained — all imports are resolved and inlined. The output `server-bundle.js` has no `import` statements (everything is bundled). So the module loader only needs to handle loading one file: the bundle itself.

`FsModuleLoader` (from `deno_core`) handles this — it loads files from disk by `file://` URL. When the bundle has no imports, the loader is only called once.

If Vite does leave any imports unresolved (unlikely with `noExternal: true`), we'd see a clear error and can adjust the Vite config.

## Build Pipeline

```
1. cd app && deno task build
   → Vite reads server-entry.tsx
   → Resolves imports: react, react-dom, App.tsx
   → Bundles everything into one ESM file
   → Writes to crates/server/js/dist/server-bundle.js

2. cargo run
   → MainWorker loads js/dist/server-bundle.js as ES module
   → Module executes: calls op_get_request, renders React, calls op_send_response
   → Response sent back through channel to Axum

(No cargo build needed between JS changes during development —
 MainWorker loads from disk, not from a snapshot)
```

**Development benefit:** Since we dropped snapshots in Phase 2a, JS changes only need `deno task build` — no `cargo build` required. Just restart the server.

## Type Declarations for Deno.core.ops

TypeScript will complain about `Deno.core.ops` since it doesn't know about our custom ops. Options:

1. **`// @ts-ignore`** — quick and dirty
2. **`declare` block** — proper:
   ```typescript
   // app/types/deno.d.ts
   declare namespace Deno {
     namespace core {
       const ops: {
         op_get_request(): { method: string; path: string; query: string | null; headers: [string, string][] };
         op_send_response(response: { status: number; headers: [string, string][]; body: string }): void;
         op_log(msg: string): void;
       };
     }
   }
   ```
3. **Wrapper module** — `app/runtime/ops.ts` that exports typed functions. Other code imports from there.

Start with option 2. It's minimal and gives type safety.

## Implementation Steps

### Step 1: Deno workspace scaffold
- Create root `deno.json` with workspace config
- Create `app/deno.json` with React deps and build task
- Run `deno install` in root to verify resolution
- Verify: `deno check app/server-entry.tsx` (after creating the source files)

### Step 2: React source files
- Create `app/components/App.tsx`
- Create `app/server-entry.tsx`
- Create `app/types/deno.d.ts` for op type declarations
- Verify: `deno check app/server-entry.tsx` passes

### Step 3: Vite config and first build
- Create `app/vite.config.mts`
- Run `cd app && deno task build`
- Verify: `crates/server/js/dist/server-bundle.js` exists
- Inspect the output:
  - Is it ESM? (should have no `export` at top level since it's entry, but should use ESM internally)
  - Is it self-contained? (no `import` from external packages)
  - Does it contain React's `renderToString`?
  - Does it reference `Deno.core.ops`?

### Step 4: Load bundle in MainWorker
- Update `runtime.rs` to point at `js/dist/server-bundle.js`
- `cargo run`
- `curl http://localhost:3000/`
- Verify output contains `<main><h1>Diamond</h1><p>It works.</p></main>`

### Step 5: Debug any issues
Likely issues and fixes:
- **Missing globals** (`process`, `Buffer`, etc.) — add Vite `define` or polyfill in the entry
- **Permission errors** — if using deny-all permissions, some React internals might need APIs we haven't allowed. Switch to `allow_all()` temporarily to identify what's needed
- **Module resolution errors** — if Vite left imports unresolved, tighten `noExternal` config

### Step 6: Add a second route
- Add `/about` with an `About.tsx` component
- Simple switch/case in server-entry.tsx
- Proves multi-component rendering works through Vite

### Step 7: Gitignore and build orchestration
- Add `crates/server/js/dist/` to `.gitignore`
- Add a root-level build task or Makefile:
  ```
  build: deno task --cwd app build && cargo build
  dev: deno task --cwd app dev & cargo run
  ```

## Key Risk: Vite SSR + Deno Compatibility

Vite's SSR build normally targets Node.js. With `noExternal: true`, it should bundle everything and produce environment-agnostic ESM. But some things to watch:

- **React's server rendering** uses `TextEncoder`/`TextDecoder` — MainWorker provides these
- **Vite might inject Node.js shims** — `process`, `__dirname`, etc. The `define` config should handle `process.env.NODE_ENV`. Others may surface.
- **`@vitejs/plugin-react`** uses Babel for JSX transform. Deno runs Vite, which runs Babel — all through npm packages resolved by Deno.

If Deno + Vite doesn't work smoothly, fallback: use `deno compile` or run Vite through Node.js for the build step only (build tool ≠ runtime).

## What Comes After

- **React Router** — replace the switch/case with React Router v7 route matching and loaders
- **RSC entry points** — split into rsc/ssr/client entries per React Router's model
- **Client build** — Vite client bundle, script tags, hydration
- **Streaming** — `renderToReadableStream` + streaming ops
- **Block renderer** — `BlockRenderer` component walking JSON block tree
- **RPC ops** — data fetching from the Rust host

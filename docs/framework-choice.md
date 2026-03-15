# Framework Choice: React Router v7 in a Deno Worker

**Date**: 2026-03-14
**Status**: Accepted

## Decision

React 19 + React Router v7 with RSC, running entirely inside a Deno Worker. The main Deno process handles HTTP, database, and auth. React Router handles routing, data loading, and rendering in the worker.

## Why React Router in a Worker

React Router wants to own the full request lifecycle — routing, loaders, rendering. Rather than fighting that by splitting it apart, we give it the whole lifecycle inside the worker. The worker IS a React Router app. Loaders call RPC to get data from the main process. From React Router's perspective, it's just async functions that return data.

```typescript
// Totally normal React Router loader — RPC is invisible
export async function loader({ params }: Route.LoaderArgs) {
  const post = await rpc.getPostBySlug(params.slug)
  return { post }
}
```

The route config exists in both the worker (for server rendering) and the client (for hydration and navigation). React Router handles this — shared route definitions are its core feature.

## Why RSC Wins

- The "hole-in-the-middle" pattern (server-rendered children inside client components) is a first-class, stable feature. No other framework has this solved.
- Three-tier rendering (static/server/client) maps 1:1 to RSC's component model.
- React Router v7 provides ~7,500 lines of infrastructure for free (streaming SSR, Flight protocol, selective hydration, routing, data loaders, error boundaries, HMR, build tooling).

## Why a Worker

- **Security boundary** — plugins and themes render in the worker, which has restricted Deno permissions. No filesystem, no database, no unrestricted network.
- **Hot reload** — change routes or templates, restart only the worker. Main process stays up. Database, auth, sessions unaffected.
- **Future scaling** — worker pool for concurrent rendering under load. Same architecture, multiple instances.

## Alternatives Rejected

**React Router as the main server**: No separation between data and rendering. Plugins could access the database directly. No hot reload of rendering without restarting everything.

**Custom RSC server (no React Router)**: ~1,000-1,200 lines to rebuild what React Router provides. The routing, data loading, error boundaries, and client hydration coordination are genuinely hard problems already solved.

**Astro**: Islands are independent, not composable. Can't nest server content inside client wrappers.

**SvelteKit**: No per-component selective hydration. The "hole-in-the-middle" pattern has no clean equivalent.

**SolidJS/SolidStart**: Server components not production-ready.

## Stack

- **Runtime**: Deno (main process + worker)
- **Framework**: React 19 + React Router v7 (in worker)
- **Build**: Vite + @vitejs/plugin-rsc
- **Database**: SQLite (main process only)
- **Language**: TypeScript

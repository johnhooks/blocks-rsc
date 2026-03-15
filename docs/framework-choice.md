# Framework Choice: React RSC via React Router v7

**Date**: 2026-03-14
**Status**: Accepted

## Decision

Use React 19 + React Router v7 with RSC as the rendering foundation.

## Context

Evaluated Svelte/SvelteKit, SolidJS/SolidStart, Astro, Qwik, and Web Components against React RSC. The core problem is block composition — blocks nest arbitrarily, and interactive blocks can wrap server-rendered blocks which wrap static blocks.

## Why RSC Wins

- The "hole-in-the-middle" pattern (server-rendered children inside client components) is a first-class, stable feature. No other framework has this solved.
- Three-tier rendering (static/server/client) maps 1:1 to RSC's component model — it's what RSC was designed for.
- React Router v7 provides ~7,500 lines of infrastructure for free (streaming SSR, Flight protocol, selective hydration, routing, data loaders, error boundaries, HMR, build tooling).
- We write ~1,200 lines of domain code. Leverage ratio of 6:1.

## Alternatives Rejected

**Astro**: Islands are independent, not composable. Can't nest server content inside client wrappers. Server Islands are top-level deferred fetches, not composable children.

**SvelteKit**: No per-component selective hydration — page-level all-or-nothing. Would need community packages (`sveltekit-islands`) for partial hydration. Async SSR still experimental (Svelte 5.36+). The "hole-in-the-middle" pattern has no clean equivalent.

**SolidJS/SolidStart**: `unstable_island` is experimental. Server components not shipped in SolidStart 1.0. The composition story for mixed server/client rendering isn't production-ready. Fine-grained reactivity advantages matter less for a content-rendering system where most blocks are static.

**Qwik**: Resumability (O(1) startup) is compelling for large block trees, but locks you into a small ecosystem. All state must be serializable. No multi-framework composition. Solves a different problem than ours.

**Web Components + Declarative Shadow DOM**: The only truly framework-agnostic option, and DSD now works cross-browser. But no built-in streaming SSR, Shadow DOM creates styling challenges for content blocks, and slot-based composition is more limited than RSC children.

## What React Router v7 Provides

- RSC rendering engine (Flight protocol, streaming, hydration)
- File-based routing with URL params
- Server-side data loaders
- Error boundaries
- Streaming SSR via Suspense
- Selective hydration (only client components)
- Code splitting (automatic for client components)
- Vite-based build tooling with HMR
- TypeScript-first

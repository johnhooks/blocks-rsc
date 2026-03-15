# blocks-rsc

A modern block-based content system built on React Server Components. Inspired by WordPress Gutenberg's block model, but architecturally independent.

## What

A rendering engine that takes a JSON tree of typed blocks and renders them via React 19 + React Router v7 with RSC. Blocks are categorized into three tiers:

- **Static blocks** (paragraph, heading, image) — Server Components, zero JS to client
- **Server blocks** (user-profile, recent-posts) — Async Server Components, fetch data during render, zero JS to client
- **Client blocks** (counter, tabs, form) — Client Components, selectively hydrate with only their JS

Blocks nest arbitrarily. Interactive client blocks can wrap server-rendered content via RSC's "hole-in-the-middle" composition pattern.

## Why

RSC is the only framework where the block composition problem is fully solved — server-rendered children inside client component wrappers, streaming SSR via Suspense, and selective hydration are all first-class features. React Router v7 provides the infrastructure (routing, data loading, streaming, bundling) so we focus on the block system itself.

## Block Format

Blocks are JSON. HTML is only a rendered output, never a source format.

```json
{
  "type": "form",
  "props": { "action": "/submit" },
  "children": [
    { "type": "heading", "props": { "level": 2, "content": "Sign Up" } },
    { "type": "user-profile", "props": { "userId": "123" } },
    { "type": "text-input", "props": { "name": "email", "required": true } }
  ]
}
```

All data lives in props. Components render entirely from props. Single source of truth.

## Key Docs

- `docs/framework-choice.md` — Why React RSC, alternatives evaluated
- `docs/block-format.md` — JSON block format, props-as-source-of-truth, theme templates
- `docs/rendering-model.md` — Three-tier rendering, RSC composition, BlockRenderer
- `docs/gutenberg-inspiration.md` — What we keep/drop from Gutenberg

## Stack

- React 19 + React Router v7 (RSC)
- TypeScript
- Vite (via React Router)

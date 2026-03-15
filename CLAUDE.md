# blocks-rsc

A reimagined blog engine inspired by WordPress. Takes the best ideas — blocks, taxonomies, template hierarchy — and rebuilds them on React Server Components with a writing-first philosophy.

## Why

WordPress started as a blog and became a page builder. Gutenberg's block editor is too complex for writing — it solves code-free web design at the cost of the blogging experience. The block *concept* is right. The implementation is overengineered for what a blog needs.

This project asks: what if WordPress had stayed true to blogging but got modern rendering architecture?

## How

Two-process Deno architecture. Main process owns data (SQLite, auth, REST API). Render worker runs React Router v7 with RSC, fetches data via RPC, streams rendered output back. Blocks are JSON (type, props, children) — HTML is only rendered output. Themes are JSON block templates + CSS. Plugins run in the render worker as React components.

## Reference Projects

- `~/Projects/wordpress-1.0-platinum` — Original WordPress 1.0 source (the roots)
- `~/Projects/wordpress-develop` — Modern WordPress (schema, patterns, 20 years of evolution)
- `~/Projects/heidelberg` — Prior Go-based WordPress reimagination (repository patterns, auth, block parser)
- `~/Projects/blog` — RSC/Flight/Fizz research and architectural writing

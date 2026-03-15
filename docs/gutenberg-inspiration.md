# Relationship to Gutenberg

**Date**: 2026-03-14
**Status**: Accepted

## Decision

Build a from-scratch block-based blog engine. Inspired by Gutenberg's ideas, but our own format, our own editor, our own renderer. Not a Gutenberg host, not chasing compatibility.

## What We Take From Gutenberg

- **Content as a tree of typed blocks** — not a monolithic HTML blob. Each block has a type, props, and optional children.
- **Composability** — blocks nest inside blocks.
- **Block-level editing** — each block is its own editing unit.
- **Three-tier rendering** — static (zero JS), server (async data), client (interactive hydration).
- **Template hierarchy** — single, archive, search, 404. Same concept, same purpose.
- **Database schema** — modern WordPress table structure (posts, terms, users, options). Proven over 20 years.

## What We Do Differently

- **JSON block format** — not HTML comments. `JSON.parse()`, not a custom parser. All data in props, no innerHTML split.
- **Our own editor** — not hosting Gutenberg. A writing-first editor for a focused block set, not a page builder with 400+ block types.
- **Our own block catalog** — paragraph, heading, image, quote, code, list, embed, and a handful more. Designed for blogging, not web design.
- **Designed for hydration** — Gutenberg assumed static HTML output (no hydration), so it put attributes in the DOM and sourced them back out. We design for hydration from day one — JSON props are complete, the React component is the single source of truth.
- **One component per block** — no edit/save/render_callback split. One React component, used everywhere.
- **Themes are inert** — JSON block templates + CSS. No executable theme code. Gutenberg's `theme.json` is heading the right direction but carries too much legacy.
- **CSS custom properties for theming** — design tokens flow through native CSS variables, not a PHP-to-inline-styles pipeline.

## Why Not Host Gutenberg

Gutenberg is a moving target with a massive surface area. It's possible to host it outside WordPress (proven in the heidelberg project), but keeping up with upstream changes — especially as the editor evolves with AI features — is not sustainable for this project. Building our own editor means we control the scope, the format, and the pace.

## The Guiding Principle

Gutenberg answered "how do you build a code-free page builder." We're answering "how do you build the best block-based writing tool for a blog." Different question, different answer, same roots.

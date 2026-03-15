# Themes

**Date**: 2026-03-14
**Status**: Accepted

## What a Theme Is

JSON block templates + CSS. No executable code. A theme controls layout and visual styling but never runs logic.

## Structure

```
theme/
├── templates/
│   ├── index.json        # homepage
│   ├── single.json       # single post
│   ├── archive.json      # post list
│   ├── search.json       # search results
│   └── 404.json          # not found
├── parts/
│   ├── header.json       # site header
│   ├── footer.json       # site footer
│   └── sidebar.json      # sidebar
├── styles.css            # all visual styling
└── theme.toml            # metadata + config schema
```

## Templates

A template is a JSON block tree that defines page structure:

```json
{
  "blocks": [
    { "type": "template-part", "props": { "slug": "header" } },
    {
      "type": "group",
      "props": { "layout": "constrained" },
      "children": [
        { "type": "post-title" },
        { "type": "post-content" }
      ]
    },
    { "type": "template-part", "props": { "slug": "sidebar" } },
    { "type": "template-part", "props": { "slug": "footer" } }
  ]
}
```

The engine parses the template, composes it with the post's content blocks, and renders the combined tree via RSC. Same block renderer, same components — templates and content are both block trees.

## Template Hierarchy

Which template renders for which request:

| Request | Template | Fallback |
|---------|----------|----------|
| Home | `index.json` | — |
| Single post | `single.json` | `index.json` |
| Category/tag/author archive | `archive.json` | `index.json` |
| Date archive | `archive.json` | `index.json` |
| Search results | `search.json` | `archive.json` |
| Page | `page.json` | `single.json` |
| Not found | `404.json` | `index.json` |

## Styling with CSS Custom Properties

Themes define design tokens as CSS custom properties. Blocks consume them. The platform is the design system.

### Theme defines the tokens

```css
/* styles.css */
:root {
  --color-primary: #206020;
  --color-on-primary: #fff;
  --color-surface: #fff;
  --color-on-surface: #333;
  --color-border: #ddd;

  --font-body: Georgia, serif;
  --font-heading: inherit;
  --font-mono: "Courier New", monospace;

  --space-xs: 0.25rem;
  --space-sm: 0.5rem;
  --space-md: 1rem;
  --space-lg: 2rem;
  --space-xl: 4rem;

  --content-width: 40rem;
  --wide-width: 60rem;

  --radius: 0.25rem;
}
```

### Blocks consume the tokens

```css
.block-paragraph {
  font-family: var(--font-body);
  color: var(--color-on-surface);
}

.block-heading {
  font-family: var(--font-heading);
}

.block-quote {
  border-left: 3px solid var(--color-primary);
  padding-left: var(--space-md);
}

.block-code {
  font-family: var(--font-mono);
  background: var(--color-surface);
  border: 1px solid var(--color-border);
  border-radius: var(--radius);
  padding: var(--space-sm) var(--space-md);
}
```

### User customization overrides the tokens

The theme declares what's user-customizable in `theme.toml`. The engine maps config values to CSS custom property overrides injected into the page:

```toml
[theme]
name = "Platinum"
description = "A love letter to WordPress 1.0"

[config.primaryColor]
type = "color"
property = "--color-primary"
default = "#206020"

[config.fontFamily]
type = "font"
property = "--font-body"
default = "Georgia, serif"

[config.contentWidth]
type = "length"
property = "--content-width"
default = "40rem"
```

When a user changes `primaryColor` to `#3366cc`, the engine injects:

```css
:root { --color-primary: #3366cc; }
```

One line of CSS. Every block that references `--color-primary` updates automatically. No build step, no component re-render, no theme provider.

## Why Custom Properties

- **Native cascade** — overrides work the way CSS already works. No runtime, no framework dependency.
- **No mapping layer** — WordPress needs `theme.json` → PHP → inline styles → CSS because it predates custom properties. We don't.
- **Scoped overrides** — a block or section can override a token for its subtree. `style="--color-primary: red"` on any element, and everything inside it responds.
- **Media queries** — themes can make tokens responsive without the engine knowing about breakpoints.
- **Inspector-friendly** — tokens are visible in browser devtools. Change a property, see the result instantly.

## Why Not Executable Themes

Themes don't run code because they don't need to. Layout is block composition. Styling is CSS. Customization is config values mapped to CSS variables. There's nothing a theme needs to *do* that requires JavaScript execution.

This also means themes are safe by construction — no security review needed, no sandboxing, no risk of a theme accessing the database or filesystem.

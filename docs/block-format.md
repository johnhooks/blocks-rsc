# Block Format: JSON

**Date**: 2026-03-14
**Status**: Accepted

## Decision

Store and author blocks as JSON. HTML is only a rendered output, never a source format.

## The Flow

```
JSON block tree (stored in DB / template files)
    ↓
RSC renders from props (server)
    ↓
HTML streams to browser (rendered output)
```

## Why JSON

- `JSON.parse()` — one call, zero dependencies, zero edge cases.
- HTML comment parsing requires a third-party parser solving a problem we created by choosing a complex format.
- Themes and post content are both editor output, not hand-authored — human readability of the source format is not a priority.
- Trivially programmable: reorder blocks, inject blocks, transform trees, validate against schemas, type-check with TypeScript.
- One format everywhere — storage, API, editor state, templates. No format conversion at runtime.
- Clean diffs in version control.

## Alternatives Considered

**Gutenberg HTML comments** (`<!-- wp:paragraph -->...<p>text</p>...<!-- /wp:paragraph -->`): Human-readable but requires a parser, creates redundancy between attrs and innerHTML, and adds complexity for no runtime benefit since themes/content are editor-generated.

**HTML comments with all data in attrs**: Fixes Gutenberg's data-splitting problem but still requires a comment parser. The HTML between comments becomes purely decorative — if it's not the source of truth, why store it?

## Block Structure

A block has a type, optional props, and optional children:

```json
{
  "type": "heading",
  "props": { "level": 2, "content": "Hello World" }
}
```

With children (inner blocks):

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

## All Data in Props

A block's props contain ALL the data needed to render it. There is a single source of truth — the JSON block definition. HTML is always derived output.

Gutenberg splits data between `attrs` (in JSON comment) and `innerHTML` (the rendered HTML). Rich text formatting lives only in innerHTML. This creates sync issues and requires HTML parsing to extract data.

Our approach — props have everything:

```json
{
  "type": "paragraph",
  "props": {
    "content": "Hello **world** with a [link](https://example.com)",
    "align": "center",
    "fontSize": "large",
    "textColor": "primary"
  }
}
```

The component receives these props, renders HTML. The browser sees HTML. But the JSON is the source of truth.

## Theme Templates

Templates are JSON block trees:

```json
{
  "name": "single-post",
  "blocks": [
    {
      "type": "header",
      "children": [
        { "type": "site-title" },
        { "type": "navigation", "props": { "menu": "primary" } }
      ]
    },
    {
      "type": "main",
      "children": [
        { "type": "post-title" },
        { "type": "post-featured-image" },
        { "type": "post-content" },
        { "type": "comments", "props": { "perPage": 10 } }
      ]
    },
    {
      "type": "footer",
      "children": [
        { "type": "paragraph", "props": { "content": "\u00a9 2026 My Site" } }
      ]
    }
  ]
}
```

## WordPress Import

A one-time build-step converter can parse Gutenberg HTML comments into our JSON format. This is a migration tool, not a runtime concern.

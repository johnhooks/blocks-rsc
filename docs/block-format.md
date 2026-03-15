# Block Format: JSON

**Date**: 2026-03-14
**Status**: Accepted

## Decision

Store and author blocks as JSON. HTML is only a rendered output, never a source format. Not designed for human reading or editing — it's editor output and machine input.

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
- HTML comment parsing requires a custom parser solving a problem we created by choosing a complex format.
- Content and templates are editor output, not hand-authored — human readability of the source format is not a priority.
- Trivially programmable: reorder blocks, inject blocks, transform trees, validate against schemas, type-check with TypeScript.
- One format everywhere — storage, API, editor state, templates. No format conversion at runtime.
- Clean diffs in version control.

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
  "type": "group",
  "props": { "layout": "constrained" },
  "children": [
    { "type": "post-title" },
    { "type": "post-content" },
    { "type": "comments", "props": { "perPage": 10 } }
  ]
}
```

## All Data in Props

A block's props contain ALL the data needed to render it. Single source of truth. HTML is always derived output.

Gutenberg splits data between `attrs` (in JSON comment) and `innerHTML` (the rendered HTML). Rich text formatting lives only in innerHTML. This creates sync issues and requires HTML parsing to extract data.

Our approach — props have everything:

```json
{
  "type": "paragraph",
  "props": {
    "content": "Hello **world** with a [link](https://example.com)",
    "align": "center",
    "fontSize": "large"
  }
}
```

The component receives these props, renders HTML. The browser sees HTML. But the JSON is the source of truth. The HTML has real attributes in the DOM (a paragraph with alignment has the class on the `<p>`) because the component renders it that way — not because we source it from the DOM.

## Theme Templates

Templates are JSON block trees:

```json
{
  "name": "single",
  "blocks": [
    {
      "type": "template-part",
      "props": { "slug": "header" }
    },
    {
      "type": "group",
      "props": { "layout": "constrained" },
      "children": [
        { "type": "post-title" },
        { "type": "post-content" }
      ]
    },
    {
      "type": "template-part",
      "props": { "slug": "sidebar" }
    },
    {
      "type": "template-part",
      "props": { "slug": "footer" }
    }
  ]
}
```

## Rendering and Hydration

The React component is the single source of truth for rendering. Given the JSON props, it produces HTML with real DOM attributes. On hydration, React takes over the server-rendered HTML. No need to extract props from the DOM — the JSON is available to the client via the Flight payload.

```
JSON props → Component → HTML (server render)
JSON props → Component → Hydrate existing HTML (client)
```

No edit/save/render_callback split. One component, used everywhere.


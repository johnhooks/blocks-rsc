# Routing

**Date**: 2026-03-14
**Status**: Accepted

## Overview

React Router v7 handles all routing inside the render worker. Routes are defined once, used on both server (for initial render) and client (for hydration and navigation). Data loading happens in loaders via RPC to the main process.

## Route Structure

Inspired by WordPress's permalink patterns and template hierarchy, adapted for React Router:

```typescript
// app/routes.ts
import { type RouteConfig, route, index } from '@react-router/dev/routes'

export default [
  // Home / blog index
  index('routes/home.tsx'),

  // Single post
  route(':slug', 'routes/post.tsx'),

  // Archives
  route('category/:slug', 'routes/archive-category.tsx'),
  route('tag/:slug', 'routes/archive-tag.tsx'),
  route('author/:slug', 'routes/archive-author.tsx'),
  route(':year(\\d{4})', 'routes/archive-year.tsx'),
  route(':year(\\d{4})/:month(\\d{2})', 'routes/archive-month.tsx'),

  // Special pages
  route('search', 'routes/search.tsx'),
  route('feed', 'routes/feed.tsx'),

  // Pages (hierarchical catch-all, must be last)
  route('*', 'routes/page.tsx'),
] satisfies RouteConfig
```

## Route Examples

### Single Post

```typescript
// routes/post.tsx
export async function loader({ params }: Route.LoaderArgs) {
  const post = await rpc.getPostBySlug(params.slug)
  if (!post) throw new Response('Not found', { status: 404 })

  const comments = await rpc.getComments(post.id)
  const categories = await rpc.getPostTerms(post.id, 'category')

  return { post, comments, categories }
}

export default function SinglePost({ loaderData }: Route.ComponentProps) {
  const { post, comments, categories } = loaderData
  return (
    <ThemeLayout template="single">
      <article>
        <PostTitle post={post} />
        <PostMeta post={post} categories={categories} />
        <BlockRenderer blocks={post.blocks} />
        <Comments comments={comments} postId={post.id} />
      </article>
    </ThemeLayout>
  )
}
```

### Category Archive

```typescript
// routes/archive-category.tsx
export async function loader({ params, request }: Route.LoaderArgs) {
  const url = new URL(request.url)
  const page = parseInt(url.searchParams.get('page') || '1')

  const category = await rpc.getTermBySlug('category', params.slug)
  if (!category) throw new Response('Not found', { status: 404 })

  const posts = await rpc.getPosts({
    taxonomy: 'category',
    termId: category.id,
    page,
    perPage: 10
  })

  return { category, posts, page }
}
```

### Home / Blog Index

```typescript
// routes/home.tsx
export async function loader({ request }: Route.LoaderArgs) {
  const url = new URL(request.url)
  const page = parseInt(url.searchParams.get('page') || '1')

  const posts = await rpc.getPosts({ page, perPage: 10 })
  const siteConfig = await rpc.getSiteConfig()

  return { posts, page, siteConfig }
}
```

## Template Hierarchy

Routes map to theme templates following the WordPress convention:

| Route | Template | Fallback |
|-------|----------|----------|
| `/` (home) | `index.html` | — |
| `/:slug` (post) | `single.html` | `index.html` |
| `/category/:slug` | `archive.html` | `index.html` |
| `/tag/:slug` | `archive.html` | `index.html` |
| `/author/:slug` | `archive.html` | `index.html` |
| `/:year` | `archive.html` | `index.html` |
| `/search` | `search.html` | `archive.html` |
| `/*` (page) | `page.html` | `single.html` |
| (not found) | `404.html` | `index.html` |

The render worker loads the appropriate theme template (JSON block tree), composes it with the post content blocks, and renders the combined tree via RSC.

## Permalink Customization

Route config is a TypeScript file in the render worker. Changing permalink structure means updating the route config and restarting the worker. The main process stays up — no downtime for the REST API, auth, or database.

Future: permalink structure could be stored as an option in the database, with the route config generated dynamically on worker startup.

## Client-Side Navigation

React Router handles client-side navigation automatically. When a user clicks a link:

1. React Router intercepts the click
2. Fetches the new route's RSC payload (`.rsc` request)
3. Swaps the component tree — no full page reload
4. Browser history updates

This enables view transitions, smooth animations, and instant-feeling navigation while the blog is still server-rendered on first load.

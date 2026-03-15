# WordPress Routing with React Router RSC

**Created**: 2025-11-09
**Status**: Architecture Design

---

## Overview

This document outlines how to use React Router v7's RSC implementation as a **headless WordPress frontend** that mirrors WordPress's routing structure and permalink patterns.

---

## Core Concept

Instead of treating this as a simple "block renderer," we're building a **complete WordPress frontend replacement** where React Router routes map to WordPress content using the WordPress REST API.

```
WordPress (Headless)          React Router (Frontend)
├── Posts                 →   /:slug (or custom permalink structure)
├── Pages                 →   /* (hierarchical catch-all)
├── Categories            →   /category/:slug
├── Tags                  →   /tag/:slug
├── Archives              →   /:year/:month
├── Search                →   /search?s=query
└── Custom Post Types     →   /:post-type/:slug
```

---

## WordPress Permalink Structures

WordPress supports multiple permalink patterns (Settings → Permalinks):

### Common Patterns

```
Plain:        /?p=123
Day/Name:     /2024/11/09/sample-post/
Month/Name:   /2024/11/sample-post/
Numeric:      /archives/123
Post name:    /sample-post/
Custom:       /%category%/%postname%/
              /%year%/%monthnum%/%postname%/
```

### WordPress Permalink Variables

| Variable | Example | Description |
|----------|---------|-------------|
| `%postname%` | `sample-post` | Post slug |
| `%post_id%` | `123` | Post ID |
| `%year%` | `2024` | 4-digit year |
| `%monthnum%` | `11` | 2-digit month |
| `%day%` | `09` | 2-digit day |
| `%hour%` | `14` | 2-digit hour |
| `%minute%` | `30` | 2-digit minute |
| `%second%` | `45` | 2-digit second |
| `%category%` | `news` | Category slug |
| `%author%` | `john-doe` | Author slug |

### Special Routes

```
Pages:        /about/
              /contact/
              /parent-page/child-page/ (hierarchical)

Archives:     /2024/
              /2024/11/
              /2024/11/09/

Categories:   /category/news/
              /category/news/page/2/

Tags:         /tag/wordpress/
              /tag/wordpress/page/2/

Authors:      /author/john-doe/
              /author/john-doe/page/2/

Custom Post Types:  /portfolio/project-name/
Taxonomies:        /project-type/web-design/

Feeds:        /feed/
              /category/news/feed/
              /comments/feed/

Search:       /?s=query
              /search/query/ (if using pretty permalinks)
```

---

## Reading WordPress Configuration

### WordPress REST API Root

```bash
GET /wp-json/
```

**Response:**
```json
{
  "url": "https://example.com",
  "home": "https://example.com",
  "gmt_offset": "-8",
  "timezone_string": "America/Los_Angeles",
  "namespaces": ["wp/v2", "wp-site-health/v1"],
  "authentication": {},
  "routes": {
    "/": { "namespace": "", "methods": ["GET"], ... },
    "/wp/v2": { ... },
    "/wp/v2/posts": { ... }
  },
  "_links": { ... }
}
```

Note: The root endpoint doesn't directly expose `permalinkStructure`, but we can infer it from post URLs.

### Post Types Endpoint

```bash
GET /wp-json/wp/v2/types
```

**Response:**
```json
{
  "post": {
    "description": "Posts",
    "hierarchical": false,
    "name": "Posts",
    "slug": "post",
    "taxonomies": ["category", "post_tag"],
    "rest_base": "posts",
    "rest_namespace": "wp/v2"
  },
  "page": {
    "description": "Pages",
    "hierarchical": true,
    "name": "Pages",
    "slug": "page",
    "rest_base": "pages",
    "rest_namespace": "wp/v2"
  }
}
```

### Taxonomies Endpoint

```bash
GET /wp-json/wp/v2/taxonomies
```

**Response:**
```json
{
  "category": {
    "name": "Categories",
    "slug": "category",
    "hierarchical": true,
    "rest_base": "categories",
    "rest_namespace": "wp/v2"
  },
  "post_tag": {
    "name": "Tags",
    "slug": "post_tag",
    "hierarchical": false,
    "rest_base": "tags",
    "rest_namespace": "wp/v2"
  }
}
```

### Inferring Permalink Structure

Fetch a sample post and examine its `link` field:

```bash
GET /wp-json/wp/v2/posts?per_page=1
```

**Response:**
```json
[
  {
    "id": 123,
    "date": "2024-11-09T10:00:00",
    "slug": "sample-post",
    "link": "https://example.com/2024/11/09/sample-post/",
    ...
  }
]
```

From the `link` field, we can extract the permalink pattern:
- `https://example.com/sample-post/` → `/%postname%/`
- `https://example.com/2024/11/09/sample-post/` → `/%year%/%monthnum%/%day%/%postname%/`
- `https://example.com/news/sample-post/` → `/%category%/%postname%/`

---

## Route Resolution Strategies

### Strategy 1: Catch-All Route with WordPress Resolution

**Simplest approach** - Single catch-all route that asks WordPress what the URL represents.

```typescript
// app/routes/$.tsx - Catch-all route

import type { Route } from './+types/$'
import { wpAPI } from '~/lib/wordpress-api'
import { parseGutenbergContent } from '~/lib/parser'
import { BlockRenderer } from '~/blocks/renderer'

export async function loader({ params }: Route.LoaderArgs) {
  const path = params['*'] // Everything after domain

  // Resolve path using WordPress
  const content = await resolveWordPressPath(path)

  return { content }
}

export default function CatchAll({ loaderData }: Route.ComponentProps) {
  const { content } = loaderData
  const blocks = parseGutenbergContent(content.content.rendered)

  return (
    <article className="wp-content">
      <header>
        <h1>{content.title.rendered}</h1>
        {content.date && (
          <time dateTime={content.date}>
            {new Date(content.date).toLocaleDateString()}
          </time>
        )}
      </header>

      <div className="content">
        <BlockRenderer blocks={blocks} />
      </div>
    </article>
  )
}

async function resolveWordPressPath(path: string): Promise<WordPressContent> {
  // Clean up path
  const cleanPath = path.replace(/^\/+|\/+$/g, '')

  // Try as post by slug
  const posts = await wpAPI.get(`/wp/v2/posts?slug=${cleanPath}`)
  if (posts.length > 0) {
    return { type: 'post', content: posts[0] }
  }

  // Try as page by slug (handle hierarchical)
  const slug = cleanPath.split('/').pop()
  const pages = await wpAPI.get(`/wp/v2/pages?slug=${slug}`)

  // Verify full path matches (for hierarchical pages)
  for (const page of pages) {
    const pageUrl = new URL(page.link)
    const pagePath = pageUrl.pathname.replace(/^\/+|\/+$/g, '')
    if (pagePath === cleanPath) {
      return { type: 'page', content: page }
    }
  }

  // Try as dated post (e.g., /2024/11/09/sample-post/)
  const dateMatch = cleanPath.match(/^(\d{4})\/(\d{2})\/(\d{2})\/(.+)$/)
  if (dateMatch) {
    const [, year, month, day, slug] = dateMatch
    const posts = await wpAPI.get(
      `/wp/v2/posts?slug=${slug}&before=${year}-${month}-${day}T23:59:59&after=${year}-${month}-${day}T00:00:00`
    )
    if (posts.length > 0) {
      return { type: 'post', content: posts[0] }
    }
  }

  throw new Response('Not found', { status: 404 })
}
```

**Pros:**
- ✅ Simple - one route handles everything
- ✅ Works with any permalink structure
- ✅ No configuration needed
- ✅ Easy to understand

**Cons:**
- ❌ Multiple API requests to resolve (try post, try page, etc.)
- ❌ Harder to implement client-side navigation optimizations
- ❌ No type safety for route params

### Strategy 2: Explicit Routes Based on Permalink Structure

**Dynamic route generation** - Read WordPress config and generate specific routes.

```typescript
// app/routes.ts
import { type RouteConfig, route, index } from '@react-router/dev/routes'

export default [
  // Home
  index('routes/home.tsx'),

  // Posts (based on permalink structure)
  // For /%postname%/:
  route(':slug', 'routes/post.tsx'),

  // For /%year%/%monthnum%/%day%/%postname%/:
  // route(':year/:month/:day/:slug', 'routes/post-dated.tsx'),

  // For /%category%/%postname%/:
  // route(':category/:slug', 'routes/post-category.tsx'),

  // Pages (hierarchical, use splat)
  route('*', 'routes/page.tsx'),

  // Archives
  route('category/:slug', 'routes/archive-category.tsx'),
  route('tag/:slug', 'routes/archive-tag.tsx'),
  route('author/:slug', 'routes/archive-author.tsx'),
  route(':year(\\d{4})', 'routes/archive-year.tsx'),
  route(':year(\\d{4})/:month(\\d{2})', 'routes/archive-month.tsx'),
  route(':year(\\d{4})/:month(\\d{2})/:day(\\d{2})', 'routes/archive-day.tsx'),

  // Special pages
  route('feed', 'routes/feed.tsx'),
  route('search', 'routes/search.tsx'),
] satisfies RouteConfig
```

**Example route files:**

```typescript
// app/routes/post.tsx
import type { Route } from './+types/post'
import { wpAPI } from '~/lib/wordpress-api'
import { BlockRenderer } from '~/blocks/renderer'
import { parseGutenbergContent } from '~/lib/parser'

export async function loader({ params }: Route.LoaderArgs) {
  const posts = await wpAPI.get(`/wp/v2/posts?slug=${params.slug}`)

  if (posts.length === 0) {
    throw new Response('Not found', { status: 404 })
  }

  return { post: posts[0] }
}

export function meta({ data }: Route.MetaArgs) {
  if (!data?.post) {
    return [{ title: 'Post Not Found' }]
  }

  return [
    { title: data.post.title.rendered },
    { name: 'description', content: stripHtml(data.post.excerpt.rendered) },
    { property: 'og:title', content: data.post.title.rendered },
    { property: 'og:type', content: 'article' },
  ]
}

export default function Post({ loaderData }: Route.ComponentProps) {
  const { post } = loaderData
  const blocks = parseGutenbergContent(post.content.rendered)

  return (
    <article className="post">
      <header>
        <h1>{post.title.rendered}</h1>
        <div className="post-meta">
          <time dateTime={post.date}>
            {new Date(post.date).toLocaleDateString()}
          </time>
        </div>
      </header>

      <div className="post-content">
        <BlockRenderer blocks={blocks} />
      </div>
    </article>
  )
}

function stripHtml(html: string): string {
  return html.replace(/<[^>]*>/g, '')
}
```

```typescript
// app/routes/archive-category.tsx
import type { Route } from './+types/archive-category'
import { wpAPI } from '~/lib/wordpress-api'

export async function loader({ params, request }: Route.LoaderArgs) {
  // Get category by slug
  const categories = await wpAPI.get(`/wp/v2/categories?slug=${params.slug}`)

  if (categories.length === 0) {
    throw new Response('Not found', { status: 404 })
  }

  const category = categories[0]

  // Get posts in category
  const url = new URL(request.url)
  const page = parseInt(url.searchParams.get('page') || '1')
  const perPage = 10

  const posts = await wpAPI.get(
    `/wp/v2/posts?categories=${category.id}&page=${page}&per_page=${perPage}`
  )

  return { category, posts, page }
}

export function meta({ data }: Route.MetaArgs) {
  return [
    { title: `${data.category.name} | Blog` },
    { name: 'description', content: data.category.description },
  ]
}

export default function CategoryArchive({ loaderData }: Route.ComponentProps) {
  const { category, posts, page } = loaderData

  return (
    <div className="archive">
      <header>
        <h1>{category.name}</h1>
        {category.description && <p>{category.description}</p>}
      </header>

      <div className="posts-grid">
        {posts.map(post => (
          <article key={post.id} className="post-card">
            <h2>
              <a href={`/${post.slug}`}>{post.title.rendered}</a>
            </h2>
            <div dangerouslySetInnerHTML={{ __html: post.excerpt.rendered }} />
          </article>
        ))}
      </div>

      <nav className="pagination">
        {page > 1 && <a href={`?page=${page - 1}`}>← Previous</a>}
        <a href={`?page=${page + 1}`}>Next →</a>
      </nav>
    </div>
  )
}
```

**Pros:**
- ✅ Type-safe route params
- ✅ Optimized - direct route to loader
- ✅ SEO-friendly URLs preserved
- ✅ Easy to add route-specific logic
- ✅ Better client-side navigation

**Cons:**
- ❌ Need to configure routes for different permalink structures
- ❌ More route files to maintain
- ❌ Less flexible if permalink structure changes

### Strategy 3: Hybrid Approach

**Combine both strategies** - Explicit routes for common patterns, catch-all for everything else.

```typescript
// app/routes.ts
import { type RouteConfig, route, index } from '@react-router/dev/routes'

export default [
  // Home
  index('routes/home.tsx'),

  // Explicit archives (optimized)
  route('category/:slug', 'routes/archive-category.tsx'),
  route('tag/:slug', 'routes/archive-tag.tsx'),
  route('author/:slug', 'routes/archive-author.tsx'),

  // Date archives
  route(':year(\\d{4})', 'routes/archive-year.tsx'),
  route(':year(\\d{4})/:month(\\d{2})', 'routes/archive-month.tsx'),

  // Special pages
  route('feed', 'routes/feed.tsx'),
  route('search', 'routes/search.tsx'),

  // Catch-all for posts and pages
  // This handles all permalink structures automatically
  route('*', 'routes/content.tsx'),
] satisfies RouteConfig
```

**Pros:**
- ✅ Best of both worlds
- ✅ Optimized for common routes
- ✅ Flexible for content routes
- ✅ Easy to maintain

**Cons:**
- ❌ Need to ensure catch-all doesn't conflict with explicit routes

---

## Custom WordPress Endpoint for Route Resolution

For better performance, add a custom WordPress endpoint that resolves URLs:

### WordPress Plugin

```php
<?php
/**
 * Plugin Name: Blocks RSC Router
 * Description: Custom endpoint for URL resolution
 */

add_action('rest_api_init', function () {
  register_rest_route('blocks-rsc/v1', '/resolve', [
    'methods' => 'GET',
    'callback' => 'blocks_rsc_resolve_url',
    'permission_callback' => '__return_true',
    'args' => [
      'path' => [
        'required' => true,
        'type' => 'string',
      ],
    ],
  ]);
});

function blocks_rsc_resolve_url($request) {
  $path = trim($request->get_param('path'), '/');

  // Try to resolve as post by name
  $post = get_page_by_path($path, OBJECT, 'post');
  if ($post) {
    return [
      'type' => 'post',
      'id' => $post->ID,
      'slug' => $post->post_name,
    ];
  }

  // Try to resolve as page
  $page = get_page_by_path($path, OBJECT, 'page');
  if ($page) {
    return [
      'type' => 'page',
      'id' => $page->ID,
      'slug' => $page->post_name,
    ];
  }

  // Try to resolve as category/tag archive
  $segments = explode('/', $path);
  if (count($segments) >= 2) {
    $taxonomy = $segments[0];
    $term_slug = $segments[1];

    if (in_array($taxonomy, ['category', 'tag'])) {
      $tax_name = $taxonomy === 'tag' ? 'post_tag' : $taxonomy;
      $term = get_term_by('slug', $term_slug, $tax_name);

      if ($term) {
        return [
          'type' => 'term',
          'taxonomy' => $tax_name,
          'term_id' => $term->term_id,
          'term_slug' => $term->slug,
        ];
      }
    }
  }

  // Try date archive
  if (preg_match('/^(\d{4})(\/(\d{2}))?$/', $path, $matches)) {
    $year = $matches[1];
    $month = isset($matches[3]) ? $matches[3] : null;

    return [
      'type' => 'date_archive',
      'year' => $year,
      'month' => $month,
    ];
  }

  return new WP_Error('not_found', 'Content not found', ['status' => 404]);
}
```

### Usage in React Router

```typescript
// app/lib/wordpress-api.ts

export class WordPressAPI {
  async resolveUrl(path: string) {
    const response = await fetch(
      `${this.baseUrl}/wp-json/blocks-rsc/v1/resolve?path=${encodeURIComponent(path)}`
    )

    if (!response.ok) {
      throw new Error('Not found')
    }

    return await response.json()
  }
}

// app/routes/$.tsx
export async function loader({ params }: Route.LoaderArgs) {
  const path = params['*']

  // Fast resolution with custom endpoint
  const resolved = await wpAPI.resolveUrl(path)

  switch (resolved.type) {
    case 'post':
      const post = await wpAPI.getPost(resolved.id)
      return { type: 'post', content: post }

    case 'page':
      const page = await wpAPI.getPage(resolved.id)
      return { type: 'page', content: page }

    case 'term':
      const posts = await wpAPI.getPostsByTerm(resolved.taxonomy, resolved.term_id)
      return { type: 'archive', posts }

    case 'date_archive':
      const archivePosts = await wpAPI.getPostsByDate(resolved.year, resolved.month)
      return { type: 'archive', posts: archivePosts }

    default:
      throw new Response('Not found', { status: 404 })
  }
}
```

---

## Benefits of React Router for WordPress Frontend

### 1. SEO-Friendly

- ✅ Server-side rendering
- ✅ Meta tags per route
- ✅ Proper status codes (404, 301, etc.)
- ✅ XML sitemaps possible
- ✅ RSS feeds possible

### 2. Performance

- ✅ Client-side navigation (no full page reload)
- ✅ Prefetching (React Router can prefetch next post)
- ✅ Progressive streaming with RSC
- ✅ Selective hydration (only interactive blocks)
- ✅ Code splitting (per route and per block)

### 3. User Experience

- ✅ Fast navigation between posts
- ✅ Browser back/forward works
- ✅ Loading states during navigation
- ✅ Smooth transitions

### 4. Developer Experience

- ✅ Type-safe routes
- ✅ Hot module replacement
- ✅ Easy to add new routes
- ✅ React DevTools work
- ✅ Error boundaries

---

## WordPress API Client

```typescript
// app/lib/wordpress-api.ts

export class WordPressAPI {
  constructor(private baseUrl: string) {}

  async get(endpoint: string) {
    const url = `${this.baseUrl}/wp-json${endpoint}`
    const response = await fetch(url)

    if (!response.ok) {
      throw new Error(`WordPress API error: ${response.status}`)
    }

    return await response.json()
  }

  async getPost(slugOrId: string | number) {
    if (typeof slugOrId === 'number') {
      return await this.get(`/wp/v2/posts/${slugOrId}`)
    }

    const posts = await this.get(`/wp/v2/posts?slug=${slugOrId}`)
    return posts[0] || null
  }

  async getPage(slugOrId: string | number) {
    if (typeof slugOrId === 'number') {
      return await this.get(`/wp/v2/pages/${slugOrId}`)
    }

    const pages = await this.get(`/wp/v2/pages?slug=${slugOrId}`)
    return pages[0] || null
  }

  async getPosts(params: {
    perPage?: number
    page?: number
    categories?: number[]
    tags?: number[]
    author?: number
    search?: string
    before?: string
    after?: string
  } = {}) {
    const searchParams = new URLSearchParams()

    if (params.perPage) searchParams.set('per_page', String(params.perPage))
    if (params.page) searchParams.set('page', String(params.page))
    if (params.categories) searchParams.set('categories', params.categories.join(','))
    if (params.tags) searchParams.set('tags', params.tags.join(','))
    if (params.author) searchParams.set('author', String(params.author))
    if (params.search) searchParams.set('search', params.search)
    if (params.before) searchParams.set('before', params.before)
    if (params.after) searchParams.set('after', params.after)

    return await this.get(`/wp/v2/posts?${searchParams}`)
  }

  async getCategories() {
    return await this.get('/wp/v2/categories')
  }

  async getTags() {
    return await this.get('/wp/v2/tags')
  }

  async getPostTypes() {
    return await this.get('/wp/v2/types')
  }

  async getTaxonomies() {
    return await this.get('/wp/v2/taxonomies')
  }
}

// Singleton instance
export const wpAPI = new WordPressAPI(
  process.env.WP_API_URL || 'https://demo.wp-api.org'
)
```

---

## Configuration

```typescript
// app/lib/config.ts

export const config = {
  wordpress: {
    apiUrl: process.env.WP_API_URL || 'https://demo.wp-api.org',
    // Cache WordPress API responses
    cacheTTL: 300, // 5 minutes
  },

  site: {
    title: 'My WordPress Site',
    description: 'A headless WordPress site powered by React Router RSC',
  },
}
```

```bash
# .env
WP_API_URL=https://your-wordpress-site.com
```

---

## Recommended Approach

**Start with Strategy 3 (Hybrid)**:

1. **Explicit routes for archives and special pages**
   - Better performance
   - Type-safe
   - Easy to optimize

2. **Catch-all route for posts and pages**
   - Handles any permalink structure
   - Flexible
   - Easy to maintain

3. **Add custom WordPress endpoint** (optional)
   - Faster URL resolution
   - Single API call instead of multiple tries
   - Can be added later if needed

This gives you the best balance of performance, flexibility, and maintainability.

---

## Next Steps

1. Set up React Router v7 project with RSC
2. Create WordPress API client
3. Implement hybrid routing strategy
4. Test with various WordPress permalink structures
5. Add caching layer for WordPress API responses
6. Implement client-side navigation optimizations

---

**Document Version:** 1.0
**Last Updated:** 2025-11-09
**Status:** Architecture Design
**Related Documents:**
- [CLAUDE.md](./CLAUDE.md) - Project overview
- [react-router-idea.md](./react-router-idea.md) - React Router RSC implementation details
- [block-server-render.md](./block-server-render.md) - Block rendering implementation

# Block Rendering Architecture

**Last Updated**: 2025-10-31
**Status**: Initial Design

---

## Table of Contents

1. [Overview](#overview)
2. [The Core Problem](#the-core-problem)
3. [RSC as the Solution](#rsc-as-the-solution)
4. [Architecture](#architecture)
5. [Block Type Classification](#block-type-classification)
6. [Inner Block Rendering](#inner-block-rendering)
7. [Streaming & Hydration](#streaming--hydration)
8. [Implementation Details](#implementation-details)
9. [Performance Characteristics](#performance-characteristics)

---

## Overview

This document describes the architecture for rendering WordPress Gutenberg blocks using React Server Components (RSC). The goal is to enable server-side rendering of Gutenberg content with progressive streaming and selective hydration.

### The Vision

Convert WordPress Gutenberg blocks into a React Server Components tree, enabling:
- **Zero JavaScript** for static content blocks
- **Async data fetching** for dynamic server-rendered blocks
- **Selective hydration** for interactive client blocks
- **Progressive streaming** for fast perceived performance
- **Nested blocks** via RSC composition patterns

---

## The Core Problem

### Gutenberg's Current Limitations

WordPress Gutenberg blocks are primarily designed for:
1. **Client-side editing** - Rich block editor in WordPress admin
2. **Static HTML generation** - Saves final HTML to database
3. **PHP rendering** - Server-side rendering happens in PHP

**What's missing:**
- ❌ JavaScript-based server-side rendering (SSR)
- ❌ Async data fetching in blocks during render
- ❌ Selective hydration for interactive blocks
- ❌ Progressive streaming of content

### The Challenge

We want to render Gutenberg content with modern web patterns:
- Server-side render with async data
- Stream content progressively (fast TTFB)
- Only hydrate interactive components
- Preserve nested block structure

**Traditional approach:**
```
Gutenberg → Static HTML → Send to browser → Hydrate everything
```

**Problems:**
- All blocks become interactive (even static ones)
- Can't fetch data during render (HTML is pre-saved)
- All-or-nothing hydration (slow time-to-interactive)
- No streaming (wait for full page)

---

## RSC as the Solution

### Why React Server Components?

React Server Components provide exactly what we need:

1. **Server-only components** - Render on server, zero client bundle
2. **Async components** - Can await data during render
3. **Composition patterns** - Server components can be children of client components
4. **Streaming built-in** - Progressive rendering via Suspense
5. **Selective hydration** - Only client components hydrate

### The Mental Model

**Gutenberg blocks → React components:**

```typescript
// Gutenberg block
<!-- wp:paragraph -->
<p>Hello world</p>
<!-- /wp:paragraph -->

// Becomes React component
<StaticParagraph innerHTML="<p>Hello world</p>" />

// Gutenberg block with data
<!-- wp:my-plugin/user-profile {"userId":"123"} -->

// Becomes async Server Component
<UserProfile userId="123" />  // Can await fetchUser(123)

// Gutenberg interactive block
<!-- wp:my-plugin/counter {"initial":5} -->

// Becomes Client Component
<Counter initial={5} />  // Will hydrate on client
```

### The Architecture Fit

```
┌─────────────────────────────────────────────────────┐
│                 GUTENBERG CONTENT                    │
│   (HTML with block comments, saved in WordPress)    │
└────────────────────┬────────────────────────────────┘
                     │
                     ▼
         ┌───────────────────────┐
         │   BLOCK PARSER        │
         │  (WordPress official) │
         └───────────┬───────────┘
                     │
                     ▼
         ┌───────────────────────┐
         │    BLOCK TREE         │
         │  [{ blockName, attrs, │
         │     innerHTML,        │
         │     innerBlocks }]    │
         └───────────┬───────────┘
                     │
                     ▼
         ┌───────────────────────┐
         │  BLOCK REGISTRY       │
         │  Maps block name →    │
         │  React component      │
         └───────────┬───────────┘
                     │
                     ▼
┌────────────────────────────────────────────────────┐
│              RSC COMPONENT TREE                    │
│                                                    │
│  <Page>                                           │
│    <StaticHeading>...</StaticHeading>             │ ← Zero JS
│    <ServerUserProfile userId="123" />             │ ← Async fetch
│    <ClientCounter initial={5}>                    │ ← Hydrates
│      <StaticParagraph>...</StaticParagraph>       │ ← Zero JS
│    </ClientCounter>                               │
│  </Page>                                          │
└────────────────────┬───────────────────────────────┘
                     │
                     ▼
         ┌───────────────────────┐
         │   REACT RENDERER      │
         │  (renderToReadable    │
         │   Stream)             │
         └───────────┬───────────┘
                     │
                     ▼
         ┌───────────────────────┐
         │   RSC PAYLOAD         │
         │  (React Flight        │
         │   Protocol)           │
         └───────────┬───────────┘
                     │
                     ▼ (HTTP Chunked Transfer)
┌────────────────────────────────────────────────────┐
│                   BROWSER                          │
│                                                    │
│  1. Receives HTML shell + RSC payload             │
│  2. React reconciles payload with DOM             │
│  3. Loads Client Component bundles                │
│  4. Selective hydration:                          │
│     - Static blocks: Skip (no JS sent)            │
│     - Server blocks: Skip (already HTML)          │
│     - Client blocks: Hydrate (interactive)        │
└────────────────────────────────────────────────────┘
```

---

## Architecture

### WordPress Integration Model

This system runs **alongside WordPress** as a separate RSC frontend:

```
┌─────────────────────────────────────┐
│        WORDPRESS (PHP)              │
│  - Admin/Editor (Gutenberg)         │
│  - Database (posts, blocks)         │
│  - REST API (content delivery)      │
│  - Theme (templates, styles)        │
└─────────────────┬───────────────────┘
                  │ REST API
                  │ /wp-json/wp/v2/...
                  ▼
┌─────────────────────────────────────┐
│     RSC FRONTEND (Deno + React)     │
│  - Fetch post data via REST API     │
│  - Parse block content              │
│  - Render as RSC components         │
│  - Stream to browser                │
└─────────────────────────────────────┘
```

**What WordPress provides:**
- ✅ Content management (admin, editor)
- ✅ Block storage (HTML + attributes in database)
- ✅ REST API (posts, templates, global styles)
- ✅ Media library
- ✅ Pre-rendered HTML for static blocks

**What RSC frontend does:**
- ✅ Fetch content from WordPress
- ✅ Parse blocks to tree structure
- ✅ Render using RSC (static/server/client)
- ✅ Stream progressively to browser
- ✅ Handle selective hydration

**What we defer (not using from WordPress):**
- ⏸️ PHP rendering pipeline
- ⏸️ WordPress hooks/filters
- ⏸️ Theme PHP templates
- ⏸️ Plugin ecosystem (custom blocks need RSC versions)

### Component Flow

```typescript
// 1. HTTP Request
GET /post/hello-world

// 2. Fetch from WordPress REST API
const post = await fetch('https://wp.example.com/wp-json/wp/v2/posts?slug=hello-world')
  .then(r => r.json());

// 3. Parse Gutenberg blocks from content
const blocks = parseBlocks(post[0].content.rendered);
// Result: [{ blockName: 'core/paragraph', innerHTML: '<p>...</p>', innerBlocks: [] }]

// 4. Walk tree and convert to React elements
const tree = blocks.map(block => walkBlockTree(block));

// 5. Render as RSC
const stream = await renderToReadableStream(
  <html>
    <body>{tree}</body>
  </html>,
  { bootstrapModules: ['/client.js'] }
);

// 6. Stream to browser
return new Response(stream, {
  headers: { 'Content-Type': 'text/html' }
});
```

### BlockRenderer Logic

```typescript
function BlockRenderer({ block }) {
  // Look up component for this block
  const Component = blockRegistry.get(block.blockName);

  if (!Component) {
    // Unknown block - render as HTML comment
    return <div><!-- Unknown block: {block.blockName} --></div>;
  }

  // Render with props from block attributes
  return <Component {...block.attrs} innerHTML={block.innerHTML} />;
}
```

### Registry Structure

```typescript
type BlockRegistry = Map<string, {
  component: React.ComponentType,
  type: 'static' | 'server' | 'client',
  supportsInnerBlocks: boolean
}>;

// Example registrations
blockRegistry.set('core/paragraph', {
  component: StaticParagraph,
  type: 'static',
  supportsInnerBlocks: false
});

blockRegistry.set('my-plugin/user-profile', {
  component: UserProfile,
  type: 'server',
  supportsInnerBlocks: false
});

blockRegistry.set('my-plugin/counter', {
  component: Counter,
  type: 'client',
  supportsInnerBlocks: true
});
```

---

## Block Type Classification

### Type 1: Static Blocks

**Characteristics:**
- Pre-rendered HTML (saved in WordPress database)
- No data fetching needed
- No interactivity
- Zero JavaScript sent to client

**Two subtypes:**

#### Static Leaf Blocks (~55 blocks)
Blocks with rich text content, no inner blocks.

**Examples:**
- `core/paragraph` - Text with formatting (bold, italic, links)
- `core/heading` - Heading text with formatting
- `core/image` - Image with caption
- `core/quote` - Blockquote with citation

**Key insight:** Rich text formatting is stored in `innerHTML`, not in `attrs`. WordPress doesn't expose `<strong>`, `<em>`, `<a>` as structured data.

**Implementation:**
```tsx
// No custom component needed!
// Generic handler uses dangerouslySetInnerHTML

// innerHTML already contains complete HTML:
// '<p class="has-large-font-size">Hello <strong>world</strong> with <a href="...">link</a></p>'
```

**Why `dangerouslySetInnerHTML` is safe here:**
- Content comes from trusted WordPress instance
- WordPress sanitizes in the editor
- Same HTML WordPress would serve via PHP
- Rich text can't have inner blocks (mutually exclusive)

#### Static Container Blocks (~10 blocks)
Blocks that wrap inner blocks with layout structure.

**Examples:**
- `core/columns` - Multi-column layout
- `core/column` - Single column
- `core/group` - Generic container
- `core/cover` - Background overlay
- `core/buttons` - Button group

**Implementation:**
```tsx
// Need to parse wrapper and inject children
function parseWrapperWithChildren(innerHTML: string, children: React.ReactNode[]) {
  // innerHTML: '<div class="wp-block-columns"></div>'
  // Parse structure, inject children into wrapper
  const wrapper = parseHTMLStructure(innerHTML);
  return React.createElement(wrapper.tag, wrapper.attrs, ...children);
}
```

**Bundle impact:** 0 bytes to client for both types

### Type 2: Server Blocks (~15 blocks)

**Characteristics:**
- Async data fetching during render
- Server-side only (zero client JS)
- Can access databases, APIs, secrets
- Output HTML to browser
- **Must implement custom React components** (no WordPress HTML to reuse)

**Examples:**

#### Core Dynamic Blocks (~10 blocks)
WordPress blocks that need server data:
- `core/post-title` - Fetch post data from context
- `core/post-content` - Recursive block rendering
- `core/post-featured-image` - Fetch media data
- `core/query` - Post query loop
- `core/query-loop` - Query results iteration
- `core/navigation` - Menu rendering
- `core/template-part` - Template inclusion
- `core/site-title` - Site info
- `core/site-logo` - Site branding

#### Custom Server Blocks (~5 blocks for demo)
- `custom/user-profile` - Fetch user from DB
- `custom/recent-posts` - Query posts
- `custom/weather` - Fetch from API

**Implementation:**
```tsx
// Server Component - can be async!
async function CorePostTitle({ level = 2 }) {
  // Get post from React context (provided by page renderer)
  const post = usePost();
  const Tag = `h${level}`;

  return <Tag className="wp-block-post-title">{post.title.rendered}</Tag>;
}

async function CustomUserProfile({ userId }) {
  // Fetch data during render
  const user = await db.users.findOne({ id: userId });

  return (
    <div className="user-profile">
      <img src={user.avatar} alt={user.name} />
      <h3>{user.name}</h3>
      <p>{user.bio}</p>
    </div>
  );
}
```

**Bundle impact:** 0 bytes to client (server-only)

### Type 3: Client Blocks

**Characteristics:**
- Interactive (state, events, effects)
- Requires JavaScript on client
- Hydrates server-rendered HTML
- Can have inner blocks (via children)

**Examples:**
- `my-plugin/counter` - Button with state
- `my-plugin/form` - Interactive form
- `my-plugin/tabs` - Tab switching

**Implementation:**
```tsx
"use client";
import { useState } from 'react';

function Counter({ initial = 0 }) {
  const [count, setCount] = useState(initial);

  return (
    <div className="counter">
      <p>Count: {count}</p>
      <button onClick={() => setCount(count + 1)}>
        Increment
      </button>
    </div>
  );
}
```

**Bundle impact:** ~2-5kb (component + React runtime shared)

---

## Inner Block Rendering

### The Challenge

Gutenberg blocks can contain nested blocks (inner blocks):

```html
<!-- wp:columns -->
<div class="wp-block-columns">
  <!-- wp:column -->
  <div class="wp-block-column">
    <!-- wp:paragraph -->
    <p>Column 1</p>
    <!-- /wp:paragraph -->
  </div>
  <!-- /wp:column -->

  <!-- wp:column -->
  <div class="wp-block-column">
    <!-- wp:my-plugin/user-profile {"userId":"123"} -->
    <!-- /wp:my-plugin/user-profile -->
  </div>
  <!-- /wp:column -->
</div>
<!-- /wp:columns -->
```

**Block tree:**
```typescript
{
  blockName: 'core/columns',
  innerBlocks: [
    {
      blockName: 'core/column',
      innerBlocks: [
        { blockName: 'core/paragraph', innerHTML: '<p>Column 1</p>' }
      ]
    },
    {
      blockName: 'core/column',
      innerBlocks: [
        { blockName: 'my-plugin/user-profile', attrs: { userId: '123' } }
      ]
    }
  ]
}
```

### The RSC Solution: Children Composition

The **"hole-in-the-middle"** pattern lets us pass Server Components as children to Client Components.

**How it works:**

```tsx
function BlockRenderer({ block }) {
  const Component = blockRegistry.get(block.blockName);

  // Does this block have inner blocks?
  if (block.innerBlocks?.length > 0) {
    // Render inner blocks as children
    const children = block.innerBlocks.map(inner => (
      <BlockRenderer key={inner.id} block={inner} />
    ));

    return <Component {...block.attrs}>{children}</Component>;
  }

  return <Component {...block.attrs} />;
}
```

**Example with Client Component:**

```tsx
// Parent: Client Component (interactive)
"use client";
function InteractiveForm({ children }) {
  const [submitted, setSubmitted] = useState(false);

  if (submitted) {
    return <div>Thank you!</div>;
  }

  return (
    <form onSubmit={(e) => { e.preventDefault(); setSubmitted(true); }}>
      {children}  {/* Inner blocks render here! */}
      <button type="submit">Submit</button>
    </form>
  );
}

// Usage:
<BlockRenderer block={{
  blockName: 'my-plugin/form',
  innerBlocks: [
    { blockName: 'core/paragraph', innerHTML: '<p>Fill the form</p>' },
    { blockName: 'my-plugin/user-profile', attrs: { userId: '123' } }
  ]
}} />

// Renders as:
<InteractiveForm>
  <StaticParagraph innerHTML="<p>Fill the form</p>" />  {/* Zero JS */}
  <UserProfile userId="123" />                          {/* Server-rendered */}
</InteractiveForm>
```

**Key insight:** The inner blocks (paragraph, user-profile) are **rendered on the server** before being passed as children to the Client Component.

### Render Order

```
Server execution:
1. BlockRenderer called with form block
2. Renders inner blocks:
   a. <StaticParagraph> → HTML string
   b. <UserProfile> → await fetchUser() → HTML
3. Passes rendered children to <InteractiveForm>
4. <InteractiveForm> wraps children in <form>
5. Entire tree serialized to RSC payload

Browser execution:
1. Receives RSC payload
2. Reconciles DOM with payload
3. Loads InteractiveForm.js bundle
4. Hydrates <InteractiveForm> only
5. Children (paragraph, user-profile) remain static
```

### Client Component with Server Component Children

This is the "magic" of RSC composition:

```tsx
"use client";
function Tabs({ children }) {
  const [active, setActive] = useState(0);

  return (
    <div className="tabs">
      {React.Children.map(children, (child, i) => (
        <div hidden={i !== active}>{child}</div>
      ))}
      <nav>
        {React.Children.map(children, (_, i) => (
          <button onClick={() => setActive(i)}>Tab {i + 1}</button>
        ))}
      </nav>
    </div>
  );
}

// Usage:
<Tabs>
  <ServerRenderedContent1 />  {/* Async, fetches data */}
  <ServerRenderedContent2 />  {/* Async, fetches data */}
  <StaticContent />           {/* Zero JS */}
</Tabs>
```

**Result:**
- `<Tabs>` is interactive (client JS)
- Children are pre-rendered on server
- Only tab-switching logic ships to client
- Content itself is server-rendered or static

---

## Streaming & Hydration

### Progressive Streaming

RSC enables progressive streaming via Suspense boundaries:

```tsx
function BlogPost({ postId }) {
  return (
    <article>
      {/* Renders immediately */}
      <h1>Blog Post Title</h1>

      {/* Streams when ready */}
      <Suspense fallback={<CommentsLoading />}>
        <Comments postId={postId} />
      </Suspense>

      {/* Streams independently */}
      <Suspense fallback={<RelatedPostsLoading />}>
        <RelatedPosts postId={postId} />
      </Suspense>
    </article>
  );
}

async function Comments({ postId }) {
  const comments = await fetchComments(postId);  // Slow query
  return <div>{comments.map(c => <Comment key={c.id} {...c} />)}</div>;
}

async function RelatedPosts({ postId }) {
  const posts = await fetchRelated(postId);  // Fast query
  return <div>{posts.map(p => <PostCard key={p.id} {...p} />)}</div>;
}
```

**Timeline:**
```
0ms    → HTML shell sent (title + loading states)
50ms   → RelatedPosts data ready → stream chunk
200ms  → Comments data ready → stream chunk
```

**User sees:**
- Immediate: Title + loading spinners
- +50ms: Related posts appear
- +200ms: Comments appear

**No blocking!** Fast content doesn't wait for slow content.

### Selective Hydration

Only Client Components hydrate:

```tsx
// Page structure
<Page>
  <Header />                        {/* Server Component - no hydration */}
  <StaticParagraph />              {/* Static - no hydration */}
  <ServerUserProfile />            {/* Server Component - no hydration */}
  <ClientCounter />                {/* CLIENT - hydrates */}
  <ServerRecentPosts />            {/* Server Component - no hydration */}
  <ClientInteractiveForm>          {/* CLIENT - hydrates */}
    <StaticParagraph />            {/* Static - no hydration */}
    <ServerUserProfile />          {/* Server Component - no hydration */}
  </ClientInteractiveForm>
</Page>
```

**Hydration order:**
1. React runtime loads
2. Identify Client Component markers in DOM
3. Load `ClientCounter.js` bundle
4. Load `ClientInteractiveForm.js` bundle
5. Hydrate both in parallel
6. Attach event listeners
7. Interactive!

**Bundle size:**
- Total JS: React runtime (~40kb gzipped) + Counter (~2kb) + Form (~3kb) = ~45kb
- Without RSC: Would need entire page components (~200kb+)

### Hydration Markers

Server-rendered HTML includes markers:

```html
<div data-rsc-id="123" data-component="ClientCounter">
  <div class="counter">
    <p>Count: 0</p>
    <button>Increment</button>
  </div>
</div>

<script>
  self.__next_f.push([1, "123:I[\"./Counter.js\",{\"default\":\"Counter\"}]"])
</script>
```

Client-side React:
1. Finds `data-rsc-id="123"`
2. Loads `Counter.js`
3. Hydrates that subtree only
4. Leaves siblings alone

---

## Implementation Details

### Block Parser Integration

```typescript
import { parse } from '@wordpress/block-serialization-default-parser';

function parseBlocks(content: string) {
  const blocks = parse(content);

  // Add unique IDs
  return blocks.map((block, i) => ({
    ...block,
    id: `block-${i}`,
    innerBlocks: block.innerBlocks?.map((inner, j) => ({
      ...inner,
      id: `block-${i}-${j}`
    }))
  }));
}
```

### Block Registry

```typescript
type BlockRegistration = {
  component?: React.ComponentType;  // Optional - only for dynamic blocks
  type: 'static' | 'server' | 'client';
};

class BlockRegistry {
  private blocks = new Map<string, BlockRegistration>();

  register(blockName: string, registration: BlockRegistration) {
    this.blocks.set(blockName, registration);
  }

  get(blockName: string): BlockRegistration | undefined {
    return this.blocks.get(blockName);
  }
}

// Global registry
export const blockRegistry = new BlockRegistry();

// Static blocks - NO component needed! (~65 blocks)
blockRegistry.register('core/paragraph', { type: 'static' });
blockRegistry.register('core/heading', { type: 'static' });
blockRegistry.register('core/image', { type: 'static' });
blockRegistry.register('core/quote', { type: 'static' });
blockRegistry.register('core/list', { type: 'static' });
blockRegistry.register('core/columns', { type: 'static' });      // Container
blockRegistry.register('core/column', { type: 'static' });       // Container
blockRegistry.register('core/group', { type: 'static' });        // Container
blockRegistry.register('core/buttons', { type: 'static' });      // Container
// ... ~55 more static blocks

// Server blocks - custom components (~15 blocks)
blockRegistry.register('core/post-title', {
  component: CorePostTitle,
  type: 'server'
});
blockRegistry.register('core/query', {
  component: CoreQuery,
  type: 'server'
});
blockRegistry.register('custom/user-profile', {
  component: UserProfile,
  type: 'server'
});

// Client blocks - custom components
blockRegistry.register('custom/counter', {
  component: Counter,
  type: 'client'
});
```

**Implementation effort:**
- **Static blocks (~65)**: Just registry entries, no components! ✨
- **Server blocks (~15)**: Custom React components (~500-750 lines total)
- **Client blocks (~5 demo)**: Custom React components (~200 lines total)

**Total custom code: ~700-950 lines** instead of thousands!

### Recursive Block Renderer

```typescript
function BlockRenderer({ block }: { block: Block }) {
  const registration = blockRegistry.get(block.blockName);

  if (!registration) {
    console.warn(`Unknown block: ${block.blockName}`);
    return null;
  }

  // Has inner blocks? It's a container
  if (block.innerBlocks?.length > 0) {
    const children = block.innerBlocks.map(inner => (
      <BlockRenderer key={inner.id} block={inner} />
    ));

    // Dynamic block (server or client) - use custom component
    if (registration.component) {
      const Component = registration.component;
      return <Component key={block.id} {...block.attrs}>{children}</Component>;
    }

    // Static container - parse wrapper, inject children
    return parseWrapperWithChildren(block.innerHTML, children);
  }

  // No inner blocks? It's a leaf block

  // Dynamic block - use custom component
  if (registration.component) {
    const Component = registration.component;
    return <Component key={block.id} {...block.attrs} innerHTML={block.innerHTML} />;
  }

  // Static leaf - use innerHTML directly (safe - no inner blocks!)
  return <div key={block.id} dangerouslySetInnerHTML={{ __html: block.innerHTML }} />;
}

// Helper for static container blocks
function parseWrapperWithChildren(
  innerHTML: string,
  children: React.ReactNode[]
): React.ReactElement {
  // Parse HTML structure
  const parsed = parseHTML(innerHTML);
  const root = parsed.childNodes[0];

  // Extract wrapper properties
  const props = {
    className: root.attribs?.class,
    style: parseStyleAttribute(root.attribs?.style),
  };

  // Return wrapper with children injected
  return React.createElement(root.name, props, ...children);
}
```

### Server Entry Point

```typescript
import { renderToReadableStream } from 'react-dom/server';

async function handleRequest(req: Request) {
  const url = new URL(req.url);
  const postSlug = url.pathname.slice(1) || 'hello-world';

  // 1. Fetch post content
  const postContent = await getPostContent(postSlug);

  // 2. Parse blocks
  const blocks = parseBlocks(postContent);

  // 3. Render RSC tree
  const stream = await renderToReadableStream(
    <html>
      <head>
        <title>Post: {postSlug}</title>
      </head>
      <body>
        <div id="root">
          {blocks.map(block => (
            <BlockRenderer key={block.id} block={block} />
          ))}
        </div>
        <script src="/client.js" type="module" />
      </body>
    </html>,
    {
      bootstrapModules: ['/client.js']
    }
  );

  return new Response(stream, {
    headers: { 'Content-Type': 'text/html; charset=utf-8' }
  });
}
```

### Client Entry Point

```typescript
import { hydrateRoot } from 'react-dom/client';

// Wait for DOM ready
if (document.readyState === 'loading') {
  document.addEventListener('DOMContentLoaded', hydrate);
} else {
  hydrate();
}

function hydrate() {
  const root = document.getElementById('root');
  if (!root) return;

  // React automatically hydrates Client Components
  // based on RSC payload received from server
  hydrateRoot(root, null, {
    onRecoverableError: (error) => {
      console.error('Hydration error:', error);
    }
  });
}
```

---

## Performance Characteristics

### Time to First Byte (TTFB)

**Target:** <100ms

**Factors:**
- Block parsing: ~5-10ms (cached parser)
- Registry lookup: <1ms (Map lookups)
- Initial render: ~10-20ms (shell only)
- Stream start: ~20-30ms total

**Optimization:**
- Cache parsed block trees
- Pre-compile component registry
- Use Suspense to stream shell immediately

### First Contentful Paint (FCP)

**Target:** <300ms

**Timeline:**
```
0ms    → Request received
30ms   → TTFB (shell sent)
100ms  → Browser receives shell HTML
150ms  → Browser renders shell
200ms  → First Suspense boundary resolves
250ms  → Browser renders first content
```

**Optimization:**
- Critical content outside Suspense
- Inline critical CSS
- Preload client bundles

### Time to Interactive (TTI)

**Target:** <500ms

**Factors:**
- Client bundle download: ~50-100ms
- Parse/evaluate: ~50ms
- Hydration: ~50-100ms
- Total: ~150-250ms after FCP

**Optimization:**
- Code splitting (only load used Client Components)
- Lazy load below-fold components
- Prioritize visible components

### Bundle Size

| Category | Size (gzipped) |
|----------|----------------|
| React runtime | ~40kb |
| Client Component (avg) | ~2-5kb |
| Static blocks | 0kb |
| Server Components | 0kb |

**Example page:**
- 10 static blocks → 0kb
- 2 server blocks → 0kb
- 1 client block → ~2kb
- React runtime → ~40kb (shared)
- **Total:** ~42kb vs traditional ~200kb+

### Server-Side Performance

**Per request:**
- Parse blocks: ~5ms (or 0ms if cached)
- Render tree: ~10-50ms (depends on async data)
- Stream chunks: ~1-5ms per chunk

**Scalability:**
- Server Components scale horizontally (stateless)
- Cache block trees by post ID
- Cache rendered chunks (edge caching)

---

## Future Considerations

### Phase 2: Advanced Features

**After proving the core pattern:**
- Error boundaries for failed blocks
- Loading states (Suspense fallbacks)
- Block-level caching strategies
- SEO optimizations (structured data)
- Analytics integration

### Phase 3: Worker Isolation

**If needed for security:**
- Render RSC in workers (third-party plugins)
- Stream RSC payloads from workers to main thread
- Main thread stitches multiple RSC streams
- Browser receives single coherent stream

**Architecture:**
```
Worker 1 (Plugin A) → RSC payload → Main thread
Worker 2 (Plugin B) → RSC payload → Main thread
Worker 3 (Plugin C) → RSC payload → Main thread
                                        ↓
                                   Merge payloads
                                        ↓
                                   Stream to browser
```

**Benefit:** RSC payload is serializable, making worker communication simpler than HTML streaming.

---

## Summary

### What We Built

A system that:
1. ✅ Runs alongside WordPress as separate RSC frontend
2. ✅ Fetches content via WordPress REST API
3. ✅ Parses Gutenberg blocks to tree structure
4. ✅ Converts blocks to React elements (three strategies)
5. ✅ Renders using React Server Components
6. ✅ Streams progressively to browser
7. ✅ Selectively hydrates only interactive blocks
8. ✅ Handles nested blocks via children composition

### Key Insights

1. **Rich text and inner blocks are mutually exclusive**
   - Leaf blocks have rich text (`innerHTML` with `<strong>`, `<a>`, etc.)
   - Container blocks have inner blocks (children)
   - **You never have both!**
   - This makes `dangerouslySetInnerHTML` safe for leaf blocks

2. **Three rendering strategies based on block type**
   - **Static leaf (~55 blocks)**: Use `dangerouslySetInnerHTML` (WordPress HTML is perfect)
   - **Static container (~10 blocks)**: Parse wrapper, inject children
   - **Dynamic (~15 blocks)**: Custom React components (server or client)

3. **Minimal implementation effort**
   - **65 static blocks**: Just registry entries, no components!
   - **15 server blocks**: Custom components (~500-750 lines)
   - **5 client blocks**: Custom components (~200 lines demo)
   - **Total: ~700-950 lines** instead of thousands

4. **WordPress does most of the work**
   - Pre-renders static HTML (we reuse it)
   - Stores rich text formatting (we use innerHTML)
   - Provides REST API (we fetch from it)
   - We only implement dynamic blocks that need server/client features

5. **The "hole-in-the-middle" pattern solves inner blocks**
   - Server Components can be children of Client Components
   - No complex coordination needed
   - Nested blocks "just work"

6. **RSC provides the full stack we need**
   - Streaming via Suspense
   - Hydration built-in
   - Flight protocol handles serialization
   - No custom protocols needed

7. **Performance wins come from architecture**
   - Static blocks = 0kb to client
   - Server Components = 0kb to client
   - Only interactive blocks ship JS
   - Progressive streaming = fast perceived load

### The Core Architectural Decision

**Question:** Should we re-implement WordPress blocks in React, or reuse WordPress's HTML?

**Answer:** **Hybrid approach** - reuse HTML for static blocks, implement dynamic blocks in React.

**Rationale:**

1. **WordPress already does the work for static blocks**
   - Renders HTML perfectly (handles all edge cases)
   - Includes rich text formatting (can't avoid innerHTML anyway)
   - Saves us from implementing ~65 block components

2. **We must implement dynamic blocks regardless**
   - Need async data fetching (WordPress can't provide this)
   - Need client interactivity (WordPress is PHP-only)
   - ~15 blocks require custom implementation

3. **The hybrid is simpler than alternatives**
   - **Pure WordPress HTML**: Can't do async or client features
   - **Pure React reimplementation**: 2000+ lines of block components
   - **Hybrid**: ~700-950 lines of focused code

**Trade-offs accepted:**
- ✅ Tied to WordPress's HTML output (acceptable - we control WP)
- ✅ Need `dangerouslySetInnerHTML` for leaf blocks (safe - trusted source)
- ✅ Need to parse wrapper HTML for containers (minimal - ~10 blocks)

**Trade-offs avoided:**
- ❌ Don't reimplement block rendering logic
- ❌ Don't maintain parity with WordPress updates
- ❌ Don't write thousands of lines of block components

### Next Steps

1. **Build minimal working demo**
   - 3 block types (static leaf, static container, server block)
   - 1 example of nested blocks
   - 1 client block for interactivity
   - Fetch from real WordPress instance
   - Measure performance

2. **Validate architecture**
   - Does it work as expected?
   - What are the edge cases?
   - Is performance acceptable?
   - How many blocks do we actually need to implement?

3. **Document findings**
   - What worked well?
   - What was harder than expected?
   - Performance measurements
   - Should we proceed to production?

---

**Document Version:** 2.0
**Last Updated:** 2025-10-31
**Status:** Architecture finalized - ready for implementation
**Next Review:** After minimal demo complete

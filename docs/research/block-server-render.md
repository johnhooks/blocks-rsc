# Server Rendering All Gutenberg Blocks

**Created**: 2025-11-08
**Status**: Implementation Guide

---

## Executive Summary

This document outlines the strategy for implementing **React Server Component renderers for all Gutenberg blocks**, enabling a true RSC-based WordPress frontend with proper composition, streaming, and selective hydration.

### The Core Principle

**Every Gutenberg block becomes a React component** - even "static" blocks that WordPress already renders to HTML.

**Why:** This unlocks the full power of React Server Components:
- ✅ Single React root (clean streaming)
- ✅ Proper composition (hole-in-the-middle works)
- ✅ Streaming with Suspense boundaries
- ✅ Server Actions for forms
- ✅ Progressive enhancement
- ✅ Selective hydration

**The Cost:** Writing React components for ~65 core blocks (~3,000-5,000 lines of code)

**The Benefit:** A proper RSC architecture without hacks or workarounds

---

## Why Render Static Blocks with React?

### The Question

WordPress already renders blocks to perfect HTML. Why re-render them with React?

```html
<!-- WordPress gives us this perfect HTML: -->
<p class="has-text-align-center has-large-font-size has-primary-color">
  Hello <strong>world</strong> with <a href="...">link</a>
</p>
```

Why not just send it directly to the browser?

### The Answer: Composition

**The problem is inner blocks:**

```html
<!-- wp:columns -->
<div class="wp-block-columns">
  <!-- wp:column -->
  <div class="wp-block-column">
    <!-- wp:paragraph -->
    <p>Static content</p>
    <!-- /wp:paragraph -->
  </div>
  <!-- /wp:column -->

  <!-- wp:column -->
  <div class="wp-block-column">
    <!-- wp:custom/user-profile {"userId":"123"} -->
    <!-- This needs to fetch data from server! -->
    <!-- /wp:custom/user-profile -->
  </div>
  <!-- /wp:column -->
</div>
<!-- /wp:columns -->
```

**If we use WordPress HTML for columns:**
- ❌ Can't inject Server Component children
- ❌ Can't use hole-in-the-middle pattern
- ❌ Have to parse HTML and splice in React components (messy!)

**If columns is a React component:**
```tsx
<CoreColumns>
  <CoreColumn>
    <CoreParagraph innerHTML="<p>Static content</p>" />
  </CoreColumn>
  <CoreColumn>
    <UserProfile userId="123" />  {/* Server Component - async fetch! */}
  </CoreColumn>
</CoreColumns>
```

- ✅ Clean composition
- ✅ Server Components as children
- ✅ Streaming works naturally
- ✅ No HTML parsing hacks

**This is why we render everything with React.**

---

## Block Categorization

### Tier 1: Server Components (Leaf Blocks)

**Characteristics:**
- No inner blocks
- No client interactivity
- Can use WordPress innerHTML as content source
- Render to static HTML (0kb JS to client)

**Examples:**
- `core/paragraph` - Text with rich formatting
- `core/heading` - Headings (h1-h6)
- `core/image` - Images with captions
- `core/quote` - Blockquotes
- `core/code` - Code blocks
- `core/separator` - Horizontal rules

**Total:** ~45 blocks

**Implementation Pattern:**
```tsx
export function CoreParagraph({
  align,
  fontSize,
  textColor,
  innerHTML,
}: CoreParagraphProps) {
  const className = classNames(
    'wp-block-paragraph',
    align && `has-text-align-${align}`,
    fontSize && `has-${fontSize}-font-size`,
    textColor && `has-${textColor}-color`
  );

  // Use WordPress HTML (for Phase 1)
  return (
    <p
      className={className}
      dangerouslySetInnerHTML={{ __html: stripWrapper(innerHTML) }}
    />
  );
}
```

### Tier 2: Server Components (Container Blocks)

**Characteristics:**
- Accept `children` prop (inner blocks)
- No client interactivity
- Provide layout/structure
- Render to static HTML (0kb JS to client)

**Examples:**
- `core/columns` - Multi-column layout
- `core/column` - Single column
- `core/group` - Generic container
- `core/cover` - Background overlay
- `core/buttons` - Button group
- `core/media-text` - Media + text side-by-side

**Total:** ~10 blocks

**Implementation Pattern:**
```tsx
export function CoreColumns({
  verticalAlignment,
  children,
}: CoreColumnsProps) {
  const className = classNames(
    'wp-block-columns',
    verticalAlignment && `are-vertically-aligned-${verticalAlignment}`
  );

  return (
    <div className={className}>
      {children}
    </div>
  );
}
```

### Tier 3: Server Components (Dynamic Data)

**Characteristics:**
- Fetch data during render (async)
- No WordPress innerHTML (we generate content)
- Render to static HTML (0kb JS to client)

**Examples:**
- `core/post-title` - Fetch post data from context
- `core/post-content` - Recursive block rendering
- `core/post-featured-image` - Fetch media data
- `core/query` - Post query loop
- `core/query-loop` - Query results iteration
- `core/navigation` - Menu rendering
- `core/template-part` - Template inclusion

**Total:** ~10 blocks

**Implementation Pattern:**
```tsx
export async function CorePostTitle({
  level = 2,
  isLink = false,
}: CorePostTitleProps) {
  // Get post from React context
  const post = usePost();

  const Tag = `h${level}` as const;

  if (isLink) {
    return (
      <Tag className="wp-block-post-title">
        <a href={`/posts/${post.slug}`}>
          {post.title.rendered}
        </a>
      </Tag>
    );
  }

  return (
    <Tag className="wp-block-post-title">
      {post.title.rendered}
    </Tag>
  );
}
```

### Tier 4: Client Components (Interactive)

**Characteristics:**
- Require client-side JavaScript
- Have state, event handlers, or effects
- Can accept Server Component children (hole-in-the-middle)
- Hydrate on client

**Examples:**
- `core/button` - Click tracking, animations
- `custom/counter` - Interactive counter
- `custom/tabs` - Tab switching
- `custom/interactive-form` - Form with validation
- `custom/search` - Live search

**Total:** ~5-10 blocks (mostly custom)

**Implementation Pattern:**
```tsx
"use client";

export function CoreButton({
  url,
  text,
  backgroundColor,
  textColor,
}: CoreButtonProps) {
  const className = classNames(
    'wp-block-button__link',
    backgroundColor && `has-${backgroundColor}-background-color`,
    textColor && `has-${textColor}-color`
  );

  // Client-side interaction
  const handleClick = () => {
    analytics.track('button_click', { url });
  };

  if (url) {
    return (
      <a href={url} className={className} onClick={handleClick}>
        {text}
      </a>
    );
  }

  return (
    <button className={className} onClick={handleClick}>
      {text}
    </button>
  );
}
```

---

## Implementation Patterns

### Pattern 1: Simple Leaf Block

**Use for:** Blocks with no inner blocks, simple styling.

```tsx
// app/blocks/core/heading.tsx
export type CoreHeadingProps = {
  level?: 1 | 2 | 3 | 4 | 5 | 6;
  textAlign?: 'left' | 'center' | 'right' | 'justify';
  fontSize?: string;
  textColor?: string;
  backgroundColor?: string;
  innerHTML: string;
};

export function CoreHeading({
  level = 2,
  textAlign,
  fontSize,
  textColor,
  backgroundColor,
  innerHTML,
}: CoreHeadingProps) {
  const Tag = `h${level}` as const;

  const className = classNames(
    'wp-block-heading',
    textAlign && `has-text-align-${textAlign}`,
    fontSize && `has-${fontSize}-font-size`,
    textColor && `has-${textColor}-color`,
    backgroundColor && `has-${backgroundColor}-background-color`
  );

  return (
    <Tag
      className={className}
      dangerouslySetInnerHTML={{ __html: stripWrapper(innerHTML) }}
    />
  );
}

// Helper: Remove outer wrapper from WordPress HTML
function stripWrapper(html: string): string {
  // WordPress: '<h2 class="...">Content</h2>'
  // We need: 'Content' (we're rendering our own <h2>)
  return html.replace(/^<[^>]+>(.*)<\/[^>]+>$/s, '$1');
}
```

### Pattern 2: Container Block (No Wrapper HTML)

**Use for:** Blocks that purely provide layout structure.

```tsx
// app/blocks/core/group.tsx
export type CoreGroupProps = {
  layout?: 'default' | 'constrained' | 'flow';
  backgroundColor?: string;
  textColor?: string;
  gradient?: string;
  children: ReactNode;
};

export function CoreGroup({
  layout = 'default',
  backgroundColor,
  textColor,
  gradient,
  children,
}: CoreGroupProps) {
  const className = classNames(
    'wp-block-group',
    `is-layout-${layout}`,
    backgroundColor && `has-${backgroundColor}-background-color`,
    textColor && `has-${textColor}-color`,
    gradient && `has-${gradient}-gradient-background`
  );

  return (
    <div className={className}>
      <div className="wp-block-group__inner-container">
        {children}
      </div>
    </div>
  );
}
```

### Pattern 3: Container Block (With Wrapper HTML)

**Use for:** Blocks with complex wrapper structure we want to preserve from WordPress.

```tsx
// app/blocks/core/cover.tsx
export type CoreCoverProps = {
  url?: string;
  dimRatio?: number;
  overlayColor?: string;
  minHeight?: number;
  innerHTML: string; // Contains wrapper with background styles
  children: ReactNode;
};

export function CoreCover({
  url,
  dimRatio = 50,
  overlayColor,
  minHeight,
  innerHTML,
  children,
}: CoreCoverProps) {
  // For complex blocks, we might want to parse WordPress HTML
  // to extract inline styles, then reapply to our component

  const style = {
    backgroundImage: url ? `url(${url})` : undefined,
    minHeight: minHeight ? `${minHeight}px` : undefined,
  };

  const className = classNames(
    'wp-block-cover',
    overlayColor && `has-${overlayColor}-background-color`
  );

  return (
    <div className={className} style={style}>
      <span
        className="wp-block-cover__background"
        style={{ opacity: dimRatio / 100 }}
      />
      <div className="wp-block-cover__inner-container">
        {children}
      </div>
    </div>
  );
}
```

### Pattern 4: Server Component with Data Fetching

**Use for:** Blocks that need to fetch data during render.

```tsx
// app/blocks/core/post-featured-image.tsx
export type CorePostFeaturedImageProps = {
  isLink?: boolean;
  width?: number;
  height?: number;
};

export async function CorePostFeaturedImage({
  isLink = false,
  width,
  height,
}: CorePostFeaturedImageProps) {
  // Get post from context
  const post = usePost();

  if (!post.featured_media) {
    return null;
  }

  // Fetch media data
  const media = await wpAPI.getMedia(post.featured_media);

  const img = (
    <img
      src={media.source_url}
      alt={media.alt_text || post.title.rendered}
      width={width || media.media_details.width}
      height={height || media.media_details.height}
      className="wp-post-image"
    />
  );

  if (isLink) {
    return (
      <figure className="wp-block-post-featured-image">
        <a href={`/posts/${post.slug}`}>
          {img}
        </a>
      </figure>
    );
  }

  return (
    <figure className="wp-block-post-featured-image">
      {img}
    </figure>
  );
}
```

### Pattern 5: Client Component with Children

**Use for:** Interactive blocks that can contain other blocks.

```tsx
// app/blocks/custom/tabs.tsx
"use client";

import { useState, Children, type ReactNode } from "react";

export type TabsProps = {
  defaultTab?: number;
  children: ReactNode;
};

export function Tabs({ defaultTab = 0, children }: TabsProps) {
  const [activeTab, setActiveTab] = useState(defaultTab);
  const tabs = Children.toArray(children);

  return (
    <div className="custom-tabs">
      <nav className="tabs-nav" role="tablist">
        {tabs.map((_, index) => (
          <button
            key={index}
            role="tab"
            aria-selected={index === activeTab}
            onClick={() => setActiveTab(index)}
            className={index === activeTab ? 'active' : ''}
          >
            Tab {index + 1}
          </button>
        ))}
      </nav>

      <div className="tabs-content">
        {tabs.map((tab, index) => (
          <div
            key={index}
            role="tabpanel"
            hidden={index !== activeTab}
          >
            {tab}
          </div>
        ))}
      </div>
    </div>
  );
}

// Usage with WordPress blocks:
// <Tabs>
//   <CoreParagraph innerHTML="<p>Tab 1 content</p>" />
//   <UserProfile userId="123" />  {/* Server Component! */}
//   <CoreImage src="..." />
// </Tabs>
```

### Pattern 6: Client Component with Server Action

**Use for:** Forms and interactive elements that submit to server.

```tsx
// app/blocks/custom/comment-form.tsx
"use client";

import { useFormStatus } from "react-dom";

export type CommentFormProps = {
  postId: number;
  postSlug: string;
};

export function CommentForm({ postId, postSlug }: CommentFormProps) {
  return (
    <form action={submitComment} className="comment-form">
      <input type="hidden" name="postId" value={postId} />
      <input type="hidden" name="postSlug" value={postSlug} />

      <div className="form-field">
        <label htmlFor="author">Name</label>
        <input
          id="author"
          name="author"
          type="text"
          required
        />
      </div>

      <div className="form-field">
        <label htmlFor="content">Comment</label>
        <textarea
          id="content"
          name="content"
          required
        />
      </div>

      <SubmitButton />
    </form>
  );
}

function SubmitButton() {
  const { pending } = useFormStatus();

  return (
    <button
      type="submit"
      disabled={pending}
      className="wp-block-button__link"
    >
      {pending ? 'Submitting...' : 'Submit Comment'}
    </button>
  );
}

// Server Action
async function submitComment(formData: FormData) {
  "use server";

  const comment = {
    postId: Number(formData.get('postId')),
    author: String(formData.get('author')),
    content: String(formData.get('content')),
  };

  await db.comments.create(comment);

  revalidatePath(`/posts/${formData.get('postSlug')}`);

  return { success: true };
}
```

---

## BlockRenderer Implementation

### Core Renderer Component

```tsx
// app/blocks/renderer.tsx
import { blockRegistry } from './registry';
import type { Block } from '~/lib/types';

export function BlockRenderer({ blocks }: { blocks: Block[] }) {
  if (!blocks || blocks.length === 0) {
    return null;
  }

  return (
    <>
      {blocks.map((block) => (
        <BlockComponent key={block.id} block={block} />
      ))}
    </>
  );
}

function BlockComponent({ block }: { block: Block }) {
  const registration = blockRegistry.get(block.blockName);

  // Unknown block - render fallback
  if (!registration) {
    return <UnknownBlock block={block} />;
  }

  const Component = registration.component;

  // Container block with inner blocks
  if (block.innerBlocks && block.innerBlocks.length > 0) {
    return (
      <Component {...block.attrs} innerHTML={block.innerHTML}>
        <BlockRenderer blocks={block.innerBlocks} />
      </Component>
    );
  }

  // Leaf block
  return <Component {...block.attrs} innerHTML={block.innerHTML} />;
}

function UnknownBlock({ block }: { block: Block }) {
  if (process.env.NODE_ENV === 'development') {
    return (
      <div
        className="unknown-block"
        data-block-name={block.blockName}
        style={{
          border: '2px dashed #dc2626',
          padding: '1rem',
          margin: '1rem 0',
          backgroundColor: '#fef2f2',
          borderRadius: '0.5rem'
        }}
      >
        <strong style={{ color: '#dc2626' }}>Unknown block:</strong>{' '}
        <code>{block.blockName}</code>
        {block.attrs && Object.keys(block.attrs).length > 0 && (
          <details style={{ marginTop: '0.5rem' }}>
            <summary>Attributes</summary>
            <pre style={{ fontSize: '0.75rem', overflow: 'auto' }}>
              {JSON.stringify(block.attrs, null, 2)}
            </pre>
          </details>
        )}
      </div>
    );
  }

  // Production: silent failure or use innerHTML as fallback
  if (block.innerHTML) {
    return (
      <div
        className="wp-block-unknown"
        data-block-name={block.blockName}
        dangerouslySetInnerHTML={{ __html: block.innerHTML }}
      />
    );
  }

  return null;
}
```

### Helper Utilities

```tsx
// app/blocks/utils.ts

/**
 * Remove outer HTML wrapper from WordPress innerHTML
 * WordPress: '<p class="...">Content</p>'
 * Returns: 'Content'
 */
export function stripWrapper(html: string): string {
  return html.replace(/^<[^>]+>(.*)<\/[^>]+>$/s, '$1');
}

/**
 * Build className string from block attributes
 */
export function classNames(...classes: (string | false | undefined)[]): string {
  return classes.filter(Boolean).join(' ');
}

/**
 * Parse inline style attribute to React style object
 */
export function parseInlineStyle(styleStr: string | undefined): React.CSSProperties | undefined {
  if (!styleStr) return undefined;

  return Object.fromEntries(
    styleStr
      .split(';')
      .filter(Boolean)
      .map(pair => {
        const [key, value] = pair.split(':').map(s => s.trim());
        // Convert kebab-case to camelCase
        const camelKey = key.replace(/-([a-z])/g, (g) => g[1].toUpperCase());
        return [camelKey, value];
      })
  );
}

/**
 * Extract content from WordPress block innerHTML
 * Useful for blocks where we want the text but not the wrapper
 */
export function extractTextContent(html: string): string {
  // Simple regex approach for Phase 1
  return html.replace(/<[^>]*>/g, '');
}

/**
 * Check if block has inner blocks
 */
export function hasInnerBlocks(block: Block): boolean {
  return Boolean(block.innerBlocks && block.innerBlocks.length > 0);
}

/**
 * Get block depth (for debugging/styling)
 */
export function getBlockDepth(blockId: string): number {
  // ID format: "block-0-1-2" = depth 3
  return blockId.split('-').length - 1;
}
```

---

## Block Registry

### Registry Implementation

```tsx
// app/blocks/registry.ts
import type { ComponentType } from 'react';

export type BlockType = 'server' | 'client';

export type BlockRegistration = {
  component: ComponentType<any>;
  type: BlockType;
  supportsInnerBlocks?: boolean;
};

class BlockRegistry {
  private blocks = new Map<string, BlockRegistration>();

  register(name: string, registration: BlockRegistration) {
    this.blocks.set(name, registration);
  }

  get(name: string): BlockRegistration | undefined {
    return this.blocks.get(name);
  }

  has(name: string): boolean {
    return this.blocks.has(name);
  }

  getAll(): Map<string, BlockRegistration> {
    return this.blocks;
  }

  getByType(type: BlockType): [string, BlockRegistration][] {
    return Array.from(this.blocks.entries()).filter(
      ([_, reg]) => reg.type === type
    );
  }
}

export const blockRegistry = new BlockRegistry();
```

### Auto-Registration Pattern

```tsx
// app/blocks/registry.ts (continued)

// Import all core blocks
import { CoreParagraph } from './core/paragraph';
import { CoreHeading } from './core/heading';
import { CoreImage } from './core/image';
import { CoreList } from './core/list';
import { CoreQuote } from './core/quote';
import { CoreCode } from './core/code';
import { CorePreformatted } from './core/preformatted';
import { CorePullquote } from './core/pullquote';
import { CoreTable } from './core/table';
import { CoreVerse } from './core/verse';
// ... more imports

import { CoreColumns } from './core/columns';
import { CoreColumn } from './core/column';
import { CoreGroup } from './core/group';
import { CoreCover } from './core/cover';
import { CoreButtons } from './core/buttons';
import { CoreMediaText } from './core/media-text';
// ... more containers

import { CoreButton } from './core/button';
// ... client blocks

import { CorePostTitle } from './core/post-title';
import { CoreQuery } from './core/query';
// ... dynamic blocks

// Leaf blocks (Server Components)
blockRegistry.register('core/paragraph', {
  component: CoreParagraph,
  type: 'server',
  supportsInnerBlocks: false,
});

blockRegistry.register('core/heading', {
  component: CoreHeading,
  type: 'server',
  supportsInnerBlocks: false,
});

blockRegistry.register('core/image', {
  component: CoreImage,
  type: 'server',
  supportsInnerBlocks: false,
});

blockRegistry.register('core/list', {
  component: CoreList,
  type: 'server',
  supportsInnerBlocks: false,
});

blockRegistry.register('core/quote', {
  component: CoreQuote,
  type: 'server',
  supportsInnerBlocks: false,
});

// Container blocks (Server Components)
blockRegistry.register('core/columns', {
  component: CoreColumns,
  type: 'server',
  supportsInnerBlocks: true,
});

blockRegistry.register('core/column', {
  component: CoreColumn,
  type: 'server',
  supportsInnerBlocks: true,
});

blockRegistry.register('core/group', {
  component: CoreGroup,
  type: 'server',
  supportsInnerBlocks: true,
});

blockRegistry.register('core/cover', {
  component: CoreCover,
  type: 'server',
  supportsInnerBlocks: true,
});

// Interactive blocks (Client Components)
blockRegistry.register('core/button', {
  component: CoreButton,
  type: 'client',
  supportsInnerBlocks: false,
});

// Dynamic blocks (Server Components with data fetching)
blockRegistry.register('core/post-title', {
  component: CorePostTitle,
  type: 'server',
  supportsInnerBlocks: false,
});

blockRegistry.register('core/query', {
  component: CoreQuery,
  type: 'server',
  supportsInnerBlocks: true,
});
```

---

## Phase 1: Top 20 Blocks Implementation

### Priority List

**Goal:** Cover 90% of WordPress content with 20 blocks.

1. ✅ **core/paragraph** - Text content (most common)
2. ✅ **core/heading** - Headings h1-h6
3. ✅ **core/image** - Images with captions
4. ✅ **core/list** - Ordered/unordered lists
5. ✅ **core/quote** - Blockquotes
6. ✅ **core/columns** - Column layout (container)
7. ✅ **core/column** - Single column (container)
8. ✅ **core/group** - Generic container
9. ✅ **core/buttons** - Button group (container)
10. ✅ **core/button** - Single button (client component)
11. ✅ **core/separator** - Horizontal rule
12. ✅ **core/spacer** - Vertical spacing
13. ✅ **core/html** - Raw HTML block
14. ✅ **core/code** - Code block (preformatted)
15. ✅ **core/preformatted** - Preformatted text
16. ✅ **core/pullquote** - Pull quote (highlighted)
17. ✅ **core/table** - Tables
18. ✅ **core/video** - Video embed
19. ✅ **core/audio** - Audio embed
20. ✅ **core/file** - File download link

### Implementation Template

```tsx
// app/blocks/core/[block-name].tsx

/**
 * Core Block: [Block Name]
 *
 * WordPress Docs: https://developer.wordpress.org/block-editor/reference-guides/core-blocks/#[block-name]
 *
 * Tier: [Server Component / Client Component]
 * Inner Blocks: [Yes / No]
 * Data Fetching: [Yes / No]
 */

export type Core[BlockName]Props = {
  // Common props
  className?: string;

  // Block-specific props from WordPress attributes
  // ... (document based on block.json schema)

  // Standard props
  innerHTML: string;
  children?: ReactNode; // If supports inner blocks
};

export function Core[BlockName]({
  className,
  // ... other props
  innerHTML,
  children,
}: Core[BlockName]Props) {
  // Implementation
}
```

### Example: core/separator

```tsx
// app/blocks/core/separator.tsx

/**
 * Core Block: Separator
 *
 * Renders a horizontal rule to separate content.
 *
 * Tier: Server Component (leaf)
 * Inner Blocks: No
 * Data Fetching: No
 */

export type CoreSeparatorProps = {
  className?: string;
  opacity?: 'default' | 'css' | 'alpha-channel';
  backgroundColor?: string;
  innerHTML: string;
};

export function CoreSeparator({
  className,
  opacity = 'default',
  backgroundColor,
  innerHTML,
}: CoreSeparatorProps) {
  const separatorClassName = classNames(
    'wp-block-separator',
    className,
    opacity === 'css' && 'has-css-opacity',
    opacity === 'alpha-channel' && 'has-alpha-channel-opacity',
    backgroundColor && `has-${backgroundColor}-background-color`
  );

  return <hr className={separatorClassName} />;
}
```

### Example: core/spacer

```tsx
// app/blocks/core/spacer.tsx

/**
 * Core Block: Spacer
 *
 * Adds vertical space between blocks.
 *
 * Tier: Server Component (leaf)
 * Inner Blocks: No
 * Data Fetching: No
 */

export type CoreSpacerProps = {
  height?: number | string;
  innerHTML: string;
};

export function CoreSpacer({
  height = 100,
  innerHTML,
}: CoreSpacerProps) {
  const style: React.CSSProperties = {
    height: typeof height === 'number' ? `${height}px` : height,
  };

  return (
    <div
      className="wp-block-spacer"
      style={style}
      aria-hidden="true"
    />
  );
}
```

### Example: core/html

```tsx
// app/blocks/core/html.tsx

/**
 * Core Block: HTML
 *
 * Raw HTML content block.
 *
 * Tier: Server Component (leaf)
 * Inner Blocks: No
 * Data Fetching: No
 */

export type CoreHtmlProps = {
  innerHTML: string;
};

export function CoreHtml({ innerHTML }: CoreHtmlProps) {
  // WordPress stores raw HTML in innerHTML
  // Just render it directly
  return (
    <div
      className="wp-block-html"
      dangerouslySetInnerHTML={{ __html: innerHTML }}
    />
  );
}
```

---

## Testing Strategy

### Unit Tests

```tsx
// app/blocks/core/__tests__/paragraph.test.tsx
import { render } from '@testing-library/react';
import { CoreParagraph } from '../paragraph';

describe('CoreParagraph', () => {
  it('renders basic paragraph', () => {
    const { container } = render(
      <CoreParagraph innerHTML="<p>Hello world</p>" />
    );

    expect(container.querySelector('p')).toHaveTextContent('Hello world');
  });

  it('applies text alignment', () => {
    const { container } = render(
      <CoreParagraph
        align="center"
        innerHTML="<p>Centered</p>"
      />
    );

    expect(container.querySelector('p')).toHaveClass('has-text-align-center');
  });

  it('applies font size', () => {
    const { container } = render(
      <CoreParagraph
        fontSize="large"
        innerHTML="<p>Large text</p>"
      />
    );

    expect(container.querySelector('p')).toHaveClass('has-large-font-size');
  });
});
```

### Integration Tests

```tsx
// app/blocks/__tests__/renderer.test.tsx
import { render } from '@testing-library/react';
import { BlockRenderer } from '../renderer';
import type { Block } from '~/lib/types';

describe('BlockRenderer', () => {
  it('renders nested blocks', () => {
    const blocks: Block[] = [
      {
        id: 'block-0',
        blockName: 'core/columns',
        attrs: {},
        innerHTML: '<div class="wp-block-columns"></div>',
        innerBlocks: [
          {
            id: 'block-0-0',
            blockName: 'core/column',
            attrs: {},
            innerHTML: '<div class="wp-block-column"></div>',
            innerBlocks: [
              {
                id: 'block-0-0-0',
                blockName: 'core/paragraph',
                attrs: {},
                innerHTML: '<p>Column 1</p>',
              },
            ],
          },
          {
            id: 'block-0-1',
            blockName: 'core/column',
            attrs: {},
            innerHTML: '<div class="wp-block-column"></div>',
            innerBlocks: [
              {
                id: 'block-0-1-0',
                blockName: 'core/paragraph',
                attrs: {},
                innerHTML: '<p>Column 2</p>',
              },
            ],
          },
        ],
      },
    ];

    const { container } = render(<BlockRenderer blocks={blocks} />);

    expect(container.querySelector('.wp-block-columns')).toBeInTheDocument();
    expect(container.querySelectorAll('.wp-block-column')).toHaveLength(2);
    expect(container).toHaveTextContent('Column 1');
    expect(container).toHaveTextContent('Column 2');
  });
});
```

### E2E Tests (with Playwright)

```typescript
// e2e/blocks.spec.ts
import { test, expect } from '@playwright/test';

test('renders WordPress post with blocks', async ({ page }) => {
  await page.goto('/posts/hello-world');

  // Wait for content to load
  await page.waitForSelector('article');

  // Check that blocks rendered
  await expect(page.locator('.wp-block-paragraph')).toBeVisible();
  await expect(page.locator('.wp-block-heading')).toBeVisible();
  await expect(page.locator('.wp-block-image')).toBeVisible();
});

test('client block hydrates and becomes interactive', async ({ page }) => {
  await page.goto('/posts/interactive-demo');

  // Find counter block
  const counter = page.locator('.custom-counter');
  await expect(counter).toBeVisible();

  // Initial state
  await expect(counter.locator('p')).toHaveText('Count: 0');

  // Click increment
  await counter.locator('button', { hasText: '+' }).click();

  // State updated
  await expect(counter.locator('p')).toHaveText('Count: 1');
});

test('streaming renders progressively', async ({ page }) => {
  // Start navigation
  const responsePromise = page.goto('/posts/with-slow-blocks');

  // Wait for initial HTML
  await page.waitForSelector('h1');

  // Title should be visible before response completes
  await expect(page.locator('h1')).toBeVisible();

  // Wait for full response
  await responsePromise;

  // All blocks should now be visible
  await expect(page.locator('.wp-block-paragraph')).toHaveCount(10);
});
```

---

## Performance Optimization

### 1. Batching Static Blocks

For sequential static blocks, batch them into a single wrapper to reduce React overhead:

```tsx
function renderBlocksOptimized(blocks: Block[]) {
  const result: ReactNode[] = [];
  let staticBatch: string[] = [];

  for (const block of blocks) {
    const reg = blockRegistry.get(block.blockName);

    // Static leaf block - batch it
    if (reg?.type === 'server' && !hasInnerBlocks(block)) {
      staticBatch.push(block.innerHTML);
    } else {
      // Flush batch if any
      if (staticBatch.length > 0) {
        result.push(
          <div
            key={`batch-${result.length}`}
            dangerouslySetInnerHTML={{ __html: staticBatch.join('\n') }}
          />
        );
        staticBatch = [];
      }

      // Render dynamic/container block
      result.push(<BlockComponent key={block.id} block={block} />);
    }
  }

  // Flush remaining batch
  if (staticBatch.length > 0) {
    result.push(
      <div
        key={`batch-${result.length}`}
        dangerouslySetInnerHTML={{ __html: staticBatch.join('\n') }}
      />
    );
  }

  return result;
}
```

**Impact:** Reduces React overhead from 50 component calls to ~5-10 batches.

### 2. Suspense Boundaries

Wrap slow Server Components in Suspense to prevent blocking:

```tsx
<article>
  {/* Fast content - streams immediately */}
  <header>
    <CoreHeading level={1}>{post.title}</CoreHeading>
  </header>

  {/* Main content */}
  <BlockRenderer blocks={mainBlocks} />

  {/* Slow components - don't block initial render */}
  <Suspense fallback={<CommentsSkeleton />}>
    <Comments postId={post.id} />
  </Suspense>

  <Suspense fallback={<RelatedSkeleton />}>
    <RelatedPosts postId={post.id} />
  </Suspense>
</article>
```

### 3. Caching Block Renders

Cache rendered block HTML for static content:

```tsx
// In route loader
export async function loader({ params }: Route.LoaderArgs) {
  const post = await wpAPI.getPost(params.slug);

  // Check cache
  const cacheKey = `post:${post.id}:${post.modified}`;
  const cached = await cache.get(cacheKey);

  if (cached) {
    return { post, blocks: cached };
  }

  // Parse and cache
  const blocks = parseGutenbergContent(post.content);
  await cache.set(cacheKey, blocks, { ttl: 3600 });

  return { post, blocks };
}
```

---

## Implementation Roadmap

### Week 1: Foundation

**Day 1-2: Setup**
- ✅ React Router RSC project
- ✅ WordPress API client
- ✅ Block parser integration
- ✅ BlockRenderer component
- ✅ Registry pattern

**Day 3-4: Core Blocks (5 blocks)**
- ✅ core/paragraph
- ✅ core/heading
- ✅ core/image
- ✅ core/columns
- ✅ core/column

**Day 5: Testing**
- ✅ Unit tests for 5 blocks
- ✅ Integration test for nested blocks
- ✅ E2E test with real WordPress

**Deliverable:** Working proof-of-concept with 5 blocks

### Week 2: Expand Coverage

**Day 1-3: Common Blocks (15 more blocks)**
- ✅ core/list
- ✅ core/quote
- ✅ core/code
- ✅ core/separator
- ✅ core/spacer
- ✅ core/html
- ✅ core/preformatted
- ✅ core/pullquote
- ✅ core/table
- ✅ core/video
- ✅ core/audio
- ✅ core/file
- ✅ core/group
- ✅ core/buttons
- ✅ core/button

**Day 4: Client Blocks (2 blocks)**
- ✅ custom/counter
- ✅ custom/tabs

**Day 5: Server Blocks (3 blocks)**
- ✅ core/post-title
- ✅ core/query
- ✅ custom/user-profile

**Deliverable:** 25 blocks implemented, covers 90%+ of content

### Week 3: Polish & Production

**Day 1-2: Features**
- ✅ Error boundaries
- ✅ Loading states
- ✅ Unknown block fallbacks
- ✅ Development vs production modes

**Day 3-4: Routes**
- ✅ Homepage (recent posts)
- ✅ Category archives
- ✅ Search results

**Day 5: Performance**
- ✅ Profiling
- ✅ Optimization (batching)
- ✅ Caching strategy

**Deliverable:** Production-ready MVP

### Week 4+: Complete Library

**Remaining Blocks (~40 more):**
- Media blocks (gallery, cover, media-text)
- Embed blocks (YouTube, Twitter, Instagram, etc.)
- Widget blocks (calendar, RSS, tag cloud, etc.)
- Theme blocks (navigation, site-logo, site-title, etc.)

**Deliverable:** Complete Gutenberg block library

---

## File Structure

```
app/
├── blocks/
│   ├── core/
│   │   ├── paragraph.tsx
│   │   ├── heading.tsx
│   │   ├── image.tsx
│   │   ├── list.tsx
│   │   ├── quote.tsx
│   │   ├── code.tsx
│   │   ├── separator.tsx
│   │   ├── spacer.tsx
│   │   ├── html.tsx
│   │   ├── columns.tsx
│   │   ├── column.tsx
│   │   ├── group.tsx
│   │   ├── buttons.tsx
│   │   ├── button.tsx
│   │   ├── post-title.tsx
│   │   ├── query.tsx
│   │   └── ... (~50 more)
│   │
│   ├── custom/
│   │   ├── counter.tsx
│   │   ├── tabs.tsx
│   │   ├── user-profile.tsx
│   │   ├── comment-form.tsx
│   │   └── ... (custom blocks)
│   │
│   ├── renderer.tsx          # BlockRenderer component
│   ├── registry.ts           # Block registry
│   ├── utils.ts              # Shared utilities
│   └── __tests__/            # Tests
│       ├── renderer.test.tsx
│       └── core/
│           ├── paragraph.test.tsx
│           ├── heading.test.tsx
│           └── ...
│
├── routes/
│   ├── _index.tsx            # Homepage
│   ├── posts.$slug.tsx       # Single post
│   ├── pages.$slug.tsx       # Single page
│   └── category.$slug.tsx    # Category archive
│
├── lib/
│   ├── wordpress-api.ts      # WP REST API client
│   ├── gutenberg-parser.ts   # Block parsing
│   └── types.ts              # TypeScript types
│
└── root.tsx                  # Root layout
```

---

## Code Style Guide

### TypeScript Types

```tsx
// Always export prop types
export type Core[BlockName]Props = {
  // WordPress attributes (from block.json)
  align?: 'left' | 'center' | 'right' | 'justify';
  fontSize?: string;

  // Standard props
  className?: string;
  innerHTML: string;
  children?: ReactNode; // Only if supports inner blocks
};

// Use React.CSSProperties for styles
const style: React.CSSProperties = {
  textAlign: align,
  fontSize: fontSize ? `${fontSize}px` : undefined,
};
```

### Component Structure

```tsx
export function Core[BlockName]({
  // Destructure all props
  align,
  fontSize,
  className,
  innerHTML,
  children,
}: Core[BlockName]Props) {
  // 1. Build className
  const blockClassName = classNames(
    'wp-block-[block-name]',
    className,
    align && `has-text-align-${align}`,
    fontSize && `has-${fontSize}-font-size`
  );

  // 2. Build style object (if needed)
  const style: React.CSSProperties = {
    // ...
  };

  // 3. Return JSX
  return (
    <div className={blockClassName} style={style}>
      {children}
    </div>
  );
}
```

### Documentation

```tsx
/**
 * Core Block: [Block Name]
 *
 * [Brief description of what the block does]
 *
 * WordPress Docs: [Link to WordPress docs]
 *
 * Tier: [Server Component / Client Component]
 * Inner Blocks: [Yes / No]
 * Data Fetching: [Yes / No]
 *
 * @example
 * ```tsx
 * <Core[BlockName]
 *   align="center"
 *   fontSize="large"
 *   innerHTML="<p>Hello</p>"
 * />
 * ```
 */
```

---

## Benefits Summary

### What This Architecture Unlocks

1. **Proper RSC Composition**
   - Hole-in-the-middle pattern works perfectly
   - Server Components as children of Client Components
   - No HTML parsing hacks

2. **Streaming SSR**
   - Progressive rendering with Suspense
   - Fast content doesn't wait for slow content
   - Better perceived performance

3. **Selective Hydration**
   - Static blocks = 0kb JS
   - Server blocks = 0kb JS
   - Only interactive blocks hydrate

4. **Server Actions**
   - Forms that work without JS
   - Progressive enhancement
   - Automatic revalidation

5. **Clean Code**
   - Consistent patterns
   - Type-safe
   - Easy to test
   - Easy to extend

### The Cost

- **~1,000-2,000 lines** for Phase 1 (20 blocks)
- **~3,000-5,000 lines** total (all 65 blocks)
- **2-4 weeks** implementation time

### The Payoff

- **True RSC WordPress renderer**
- **Experimental platform** for new patterns
- **Proof-of-concept** for WordPress + React Server Components
- **Learning opportunity** for modern React patterns

---

## Conclusion

**This is the right approach** for a proper RSC-based WordPress renderer.

Yes, it requires writing React components for blocks that WordPress already renders. But this investment unlocks the full power of React Server Components:

- Proper composition (no hacks)
- Streaming and Suspense
- Server Actions
- Selective hydration
- Progressive enhancement

**This is an experiment to explore new solutions** - and that's exactly what it does.

The alternative (trying to passthrough WordPress HTML while using RSC) leads to:
- Complex HTML parsing
- Brittle composition patterns
- Loss of RSC benefits
- More code, more bugs

**Better to embrace the React model fully** and write proper components.

---

**Document Version:** 1.0
**Last Updated:** 2025-11-08
**Status:** Implementation Guide
**Next Steps:** Begin Phase 1 implementation

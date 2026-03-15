# Rendering Model

**Date**: 2026-03-14
**Status**: Accepted

## Two Kinds of Blocks

Every block renders on the server to complete the React tree. The only question is whether it also hydrates on the client.

| Kind | Renders on server | Ships JS to client | When to use |
|------|:-:|:-:|---|
| Server block | Yes | No | Default. Content, layout, data fetching. |
| Client block | Yes | Yes | Interactivity — state, event handlers, browser APIs. |

### Server Blocks (the default)

Server Components. They render on the server, produce HTML, ship zero JavaScript. Whether they fetch data or just render from props is an implementation detail — both are server blocks.

```tsx
// Pure props — no data fetching
function Heading({ level = 2, content, align }: HeadingProps) {
  const Tag = `h${level}` as const
  return <Tag className={align && `has-text-align-${align}`}>{content}</Tag>
}

// Async data fetching — still a server block, still zero JS
async function RecentPosts({ count = 5 }: RecentPostsProps) {
  const posts = await rpc.getPosts({ perPage: count })
  return (
    <ul>
      {posts.map(post => (
        <li key={post.id}><a href={`/${post.slug}`}>{post.title}</a></li>
      ))}
    </ul>
  )
}
```

Both are server blocks. Both ship zero JS. The distinction between "static" and "server" was artificial.

### Client Blocks

Client Components. They render on the server for the initial HTML, then hydrate on the client for interactivity. Only these blocks ship JavaScript — and only their own code.

```tsx
"use client"

function CommentForm({ postId }: CommentFormProps) {
  const [submitted, setSubmitted] = useState(false)
  if (submitted) return <p>Thanks for your comment!</p>
  return (
    <form onSubmit={async (e) => {
      e.preventDefault()
      await fetch(`/api/comments`, { method: 'POST', body: new FormData(e.target) })
      setSubmitted(true)
    }}>
      <textarea name="comment" required />
      <button type="submit">Submit</button>
    </form>
  )
}
```

Most blog content is server blocks. Client blocks are the exception — comment forms, search inputs, interactive embeds.

## Composition

Any block can be a child of any other block. Client blocks can wrap server blocks via the children prop — React renders the server children on the server, passes them through to the client component as pre-rendered HTML.

```tsx
// Client Component — interactive wrapper
"use client"
function Tabs({ labels, children }: TabsProps) {
  const [active, setActive] = useState(0)
  return (
    <div>
      {labels.map((label, i) => (
        <button key={i} onClick={() => setActive(i)}>{label}</button>
      ))}
      {children[active]}
    </div>
  )
}

// Server-side composition
<Tabs labels={["Info", "Comments"]}>
  <UserProfile userId={123} />        {/* Server block — 0kb JS */}
  <CommentList postId={456} />         {/* Server block — 0kb JS */}
</Tabs>
```

The Tabs component ships JavaScript for the tab switching. Its children are server-rendered HTML. RSC calls this the "hole-in-the-middle" pattern.

## BlockRenderer

The renderer walks the JSON block tree recursively, mapping types to components:

```tsx
function BlockRenderer({ blocks }: { blocks: Block[] }) {
  return (
    <>
      {blocks.map((block) => (
        <BlockComponent key={block.id} block={block} />
      ))}
    </>
  )
}

function BlockComponent({ block }: { block: Block }) {
  const Component = blockRegistry.get(block.type)

  if (!Component) return <UnknownBlock block={block} />

  if (block.children?.length) {
    return (
      <Component {...block.props}>
        <BlockRenderer blocks={block.children} />
      </Component>
    )
  }

  return <Component {...block.props} />
}
```

## Streaming

Async server blocks don't block the rest of the page. Suspense boundaries let fast content stream to the browser immediately while slower data fetches resolve independently.

## Selective Hydration

React only hydrates client components. Server blocks are inert HTML in the browser — no JavaScript attached, no hydration cost. A page with 20 server blocks and 1 client block ships JS only for that 1 block (plus the shared React runtime).

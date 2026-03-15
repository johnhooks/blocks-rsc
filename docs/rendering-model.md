# Rendering Model: Three-Tier Blocks + RSC Composition

**Date**: 2026-03-14
**Status**: Accepted

## Three Tiers

Blocks fall into three tiers based on their rendering needs:

| Tier | RSC Equivalent | JS to Client | Example |
|------|---------------|-------------|---------|
| Static | Server Component | 0 bytes | paragraph, heading, image |
| Server | Async Server Component | 0 bytes | user-profile, recent-posts, query |
| Client | Client Component | Block's JS only | counter, tabs, form |

### Static Blocks

Server Components that render from props to HTML. No data fetching, no interactivity. Zero JavaScript sent to client.

```tsx
function Heading({ level = 2, content, align }: HeadingProps) {
  const Tag = `h${level}` as const;
  return <Tag className={align && `has-text-align-${align}`}>{content}</Tag>;
}
```

### Server Blocks

Async Server Components that fetch data during render. Still zero JavaScript to client — the data fetching and rendering happens entirely on the server.

```tsx
async function UserProfile({ userId }: UserProfileProps) {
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

### Client Blocks

Client Components that hydrate on the browser. Only these blocks ship JavaScript — and only their own code.

```tsx
"use client";

function Counter({ initial = 0 }: CounterProps) {
  const [count, setCount] = useState(initial);
  return <button onClick={() => setCount(count + 1)}>{count}</button>;
}
```

## Composition: The Hard Problem

The core challenge is nesting. A real page looks like:

```
Interactive Form (client — needs state, event handlers)
  └── Server-Fetched User Profile (server — needs async data)
       └── Static Bio Text (static — zero JS)
  └── Interactive Validation (client — needs state)
       └── Static Label (static — zero JS)
```

Any tier can be a child of any other tier. Interactive blocks wrap server blocks wrap static blocks, arbitrarily deep.

### The RSC Solution: Hole-in-the-Middle

Server-rendered children are passed through client components via the children prop. React renders the children on the server before passing them to the client component.

```tsx
// Client Component — interactive wrapper
"use client";
function Form({ action, children }: FormProps) {
  const [submitted, setSubmitted] = useState(false);
  if (submitted) return <div>Thank you!</div>;
  return (
    <form onSubmit={(e) => { e.preventDefault(); setSubmitted(true); }}>
      {children}
      <button type="submit">Submit</button>
    </form>
  );
}

// Server-side — BlockRenderer composes the tree
<Form action="/submit">
  <Heading level={2} content="Sign Up" />         {/* Static — 0kb JS */}
  <UserProfile userId="123" />                     {/* Server — 0kb JS */}
  <TextInput name="email" required />              {/* Client — hydrates */}
</Form>
```

The Form component is interactive (client JS). Its children are server-rendered. Only the Form and TextInput ship JavaScript. The Heading and UserProfile are pure HTML.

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
  );
}

function BlockComponent({ block }: { block: Block }) {
  const Component = blockRegistry.get(block.type);

  if (!Component) return <UnknownBlock block={block} />;

  if (block.children?.length) {
    return (
      <Component {...block.props}>
        <BlockRenderer blocks={block.children} />
      </Component>
    );
  }

  return <Component {...block.props} />;
}
```

## Streaming

Slow server blocks don't block fast content. Suspense boundaries let static and fast content stream immediately while async blocks resolve independently.

## Selective Hydration

React only hydrates client components. Static and server blocks are pure HTML in the browser — no JavaScript attached, no hydration cost. A page with 50 static blocks and 1 interactive block ships JS only for that 1 block (plus the shared React runtime).

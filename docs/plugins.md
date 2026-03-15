# Plugins

**Date**: 2026-03-14
**Status**: Design

## What a Plugin Is

A package that can register blocks (rendered in the shared render worker) and/or a service (runs in its own isolated Deno Worker with granted permissions). One plugin can do both.

## Plugin Manifest

```toml
# plugins/contact-form/plugin.toml
[plugin]
name = "contact-form"
description = "Contact form with email notifications"

# Blocks — loaded into the render worker's block registry
[blocks]
contact-form = "blocks/ContactForm.tsx"

# Service — spawns its own worker with these grants
[service]
entry = "service/index.ts"

[service.grants]
api_routes = ["/api/contact"]
email = true
plugin_data = true
```

## Two Execution Contexts

### Blocks (Render Worker)

Block components are loaded into the shared render worker alongside built-in blocks and the theme. They render in the same React tree — full composition, single RSC pass. They get the same read-only RPC interface as everything else in the renderer.

No special permissions needed. A block is just a React component that receives props and renders.

```tsx
// plugins/contact-form/blocks/ContactForm.tsx
"use client"

export function ContactForm({ action }: { action: string }) {
  return (
    <form action={action} method="post">
      <input name="email" type="email" required />
      <textarea name="message" required />
      <button type="submit">Send</button>
    </form>
  )
}
```

### Service (Isolated Worker)

If a plugin needs to do anything beyond rendering — handle API requests, send email, access the database, make network calls, run on a schedule — it declares a service. The engine spawns a dedicated Deno Worker for that service with only the granted capabilities.

```typescript
// plugins/contact-form/service/index.ts
import { defineRoutes, sendEmail, getPluginData, setPluginData } from "@diamond/plugin-api"

defineRoutes({
  "POST /api/contact": async (req) => {
    const form = await req.formData()
    const email = form.get("email")
    const message = form.get("message")

    await sendEmail({
      to: await getPluginData("notify-email"),
      subject: `Contact from ${email}`,
      body: message
    })

    return Response.redirect("/thanks")
  }
})
```

The service worker's RPC interface is scoped to its grants:
- `api_routes` → the main process routes matching requests to this worker
- `email` → `sendEmail()` is available in the worker's API
- `plugin_data` → `getPluginData()` / `setPluginData()` scoped to this plugin
- Anything not granted doesn't exist in the worker's environment

## Grants

A plugin's service declares what it needs. The user approves on install.

| Grant | What it enables |
|-------|----------------|
| `api_routes` | Register custom HTTP endpoints (list of paths) |
| `plugin_data` | Read/write key-value storage scoped to this plugin |
| `email` | Send email via the platform's email service |
| `read_posts` | Read post content via RPC |
| `read_users` | Read user data via RPC |
| `read_comments` | Read comments via RPC |
| `write_comments` | Create/moderate comments |
| `write_posts` | Create/update posts |
| `http_out` | Outbound HTTP to specific domains (allowlist) |
| `cron` | Run on a schedule (cron expression) |

The main process enforces grants by controlling which RPC methods exist in each plugin's worker. If a plugin doesn't have `read_users`, the `getUser()` function doesn't exist in its environment. Not blocked — absent.

## Plugin Lifecycle

1. **Install** — plugin directory placed in `plugins/`. Engine reads `plugin.toml`.
2. **Approval** — user reviews requested grants. Approves or denies.
3. **Block registration** — block components loaded into render worker's registry.
4. **Service startup** — if service defined, worker spawned with granted capabilities.
5. **Runtime** — blocks render in shared tree. Service handles its routes/cron/events.
6. **Crash recovery** — if a service worker crashes, main process detects and restarts it. Render worker and other services unaffected.
7. **Deactivation** — service worker terminated. Blocks removed from registry.

## Examples

### Blocks only — no service needed

```toml
[plugin]
name = "reading-time"

[blocks]
reading-time = "blocks/ReadingTime.tsx"
```

### Service only — no blocks needed

```toml
[plugin]
name = "scheduled-backup"

[service]
entry = "service/index.ts"

[service.grants]
cron = "0 3 * * *"
read_posts = true
http_out = ["https://s3.amazonaws.com"]
```

### Both blocks and service

```toml
[plugin]
name = "comments-plus"
description = "Enhanced comments with reactions and threading"

[blocks]
comment-reactions = "blocks/Reactions.tsx"
comment-thread = "blocks/Thread.tsx"

[service]
entry = "service/index.ts"

[service.grants]
api_routes = ["/api/reactions"]
read_comments = true
write_comments = true
plugin_data = true
```

## Security Model

The main process is the single authorization gate:

- **Render worker** — shared, read-only RPC, no grants needed. Plugins here are just components.
- **Service workers** — one per plugin, scoped RPC per grants. Each service can only do what it was approved to do.
- **Main process** — enforces all grants, routes API requests to correct service workers, manages lifecycle.

A plugin's service worker physically cannot:
- Access the filesystem (Deno permission denied)
- Access the database directly (no connection, only RPC)
- Call RPC methods it wasn't granted (they don't exist in its environment)
- See other plugins' data (storage scoped by plugin ID)
- Crash other plugins (separate workers)

# Worker-Based Block Rendering

**Status**: Core Architecture (Phase 1)
**Last Updated**: 2026-03-14

> **Note**: The worker is now the core architecture, not a future optimization. React Router v7 runs entirely in the worker. Loaders call RPC to the main process for data. See `architecture.md` for the current design. This document retains the original worker pool, streaming, and plugin sandboxing details which remain relevant for scaling and security.

---

## Table of Contents

1. [Overview](#overview)
2. [Why Workers?](#why-workers)
3. [Architecture](#architecture)
4. [RSC Payload Streaming](#rsc-payload-streaming)
5. [Implementation](#implementation)
6. [Migration Path](#migration-path)
7. [Plugin Sandboxing](#plugin-sandboxing)
8. [Performance Characteristics](#performance-characteristics)
9. [When to Add Workers](#when-to-add-workers)

---

## Overview

This document describes how to move block rendering from the main thread to Deno Workers for non-blocking, sandboxed execution.

### The Concept

```
Main Thread                     Worker(s)
───────────                     ─────────
HTTP Request
     ↓
Fetch from WP API
     ↓
Parse blocks
     ↓
Send to worker ───────────────→ Receive blocks
     │                          Render RSC tree
     │                          Generate RSC payload
Wait for response ←──────────── Stream chunks back
     ↓
Stitch RSC chunks
     ↓
Stream to browser
```

**Key insight:** RSC payload is serializable, making worker communication simple.

---

## Why Workers?

### Problem: Main Thread Blocking

**Without workers (Phase 1):**
```typescript
// Main thread handles everything
const post = await wpAPI.getPost(slug);      // 50-100ms (network)
const blocks = parseBlocks(post.content);    // 5ms (parsing)
const tree = blocks.map(walkBlockTree);      // 10-50ms (rendering)
const stream = renderToReadableStream(tree); // 20-100ms (RSC generation)

// Total: 85-255ms where main thread is BLOCKED
// During this time: No other requests can be handled!
```

**Impact on concurrent requests:**
```
Request 1: ████████████████████ (200ms blocking)
Request 2:                     ████████████████████ (200ms blocking)
Request 3:                                         ████████████████████

Timeline: 0ms────────200ms────────400ms────────600ms
```

Sequential processing = Poor throughput under load.

### Solution: Workers

**With workers (Phase 3):**
```typescript
// Main thread (fast)
const post = await wpAPI.getPost(slug);      // 50-100ms (network)
const blocks = parseBlocks(post.content);    // 5ms (parsing)
dispatchToWorker(blocks);                    // 1ms (dispatch)

// Main thread is free! Can handle next request.

// Worker (isolated, parallel)
const rscPayload = await renderBlocks(blocks); // 30-150ms (async)
postMessage(rscPayload);                       // Send back
```

**Impact on concurrent requests:**
```
Request 1: ███ ← main thread work
              ████████████ ← worker rendering
Request 2: ███ (overlaps!)
              ████████████
Request 3: ███
              ████████████

Timeline: 0ms────────100ms────────200ms────────300ms
```

Parallel processing = Much better throughput!

### Additional Benefits

1. **Non-blocking HTTP server**
   - Main thread stays responsive
   - Can handle thousands of concurrent requests
   - Worker pool handles rendering

2. **Plugin sandboxing**
   - Third-party block code runs isolated
   - No file system access
   - No direct network access
   - Can't escape sandbox

3. **Parallel rendering** (future optimization)
   - Spawn multiple workers
   - Render page sections in parallel
   - Worker pool management

4. **Crash isolation**
   - Plugin crashes don't kill server
   - Worker crashes are isolated
   - Main thread stays healthy

---

## Architecture

### System Overview

```
┌────────────────────────────────────────────────────────────┐
│                      MAIN THREAD                            │
│                                                             │
│  ┌──────────────────────────────────────────────────────┐ │
│  │  HTTP Server (Deno.serve)                            │ │
│  │  - Handles incoming requests                         │ │
│  │  - Non-blocking request handling                     │ │
│  └──────────────────┬───────────────────────────────────┘ │
│                     │                                       │
│  ┌──────────────────▼───────────────────────────────────┐ │
│  │  Request Handler                                     │ │
│  │  1. Fetch post from WordPress API                   │ │
│  │  2. Parse Gutenberg blocks                          │ │
│  │  3. Dispatch to worker for rendering                │ │
│  └──────────────────┬───────────────────────────────────┘ │
│                     │                                       │
│  ┌──────────────────▼───────────────────────────────────┐ │
│  │  Worker Pool Manager                                 │ │
│  │  - Maintains pool of workers                        │ │
│  │  - Load balancing                                   │ │
│  │  - Worker lifecycle management                      │ │
│  └──────────────────┬───────────────────────────────────┘ │
│                     │ postMessage                          │
└─────────────────────┼──────────────────────────────────────┘
                      │
        ┌─────────────┼─────────────┐
        │             │             │
        ▼             ▼             ▼
   ┌────────┐    ┌────────┐    ┌────────┐
   │Worker 1│    │Worker 2│    │Worker 3│
   └────────┘    └────────┘    └────────┘
        │             │             │
        │             │             │
        ▼             ▼             ▼
┌───────────────────────────────────────────┐
│  Block Renderer (same code as Phase 1)   │
│  - walkBlockTree()                        │
│  - Render static/server/client blocks    │
│  - Generate RSC payload                   │
└───────────────┬───────────────────────────┘
                │
                ▼
        postMessage (RSC chunks)
                │
                ▼
┌─────────────────────────────────────────────────────────┐
│              MAIN THREAD                                 │
│                                                          │
│  ┌───────────────────────────────────────────────────┐ │
│  │  RSC Stream Coordinator                           │ │
│  │  - Receive RSC payload chunks from workers       │ │
│  │  - Forward to browser (passthrough)              │ │
│  └───────────────────┬───────────────────────────────┘ │
│                      │                                   │
└──────────────────────┼───────────────────────────────────┘
                       │
                       ▼
                   BROWSER
```

### Data Flow

```
1. Request arrives
   ↓
2. Main thread: Fetch post from WordPress
   ↓
3. Main thread: Parse blocks to tree
   ↓
4. Main thread: Send to worker
   {
     type: 'render',
     blocks: [...],
     postId: 123
   }
   ↓
5. Worker: Render RSC tree
   - Walk block tree
   - Render static blocks (innerHTML)
   - Render server blocks (async fetch via RPC)
   - Render client blocks (create references)
   ↓
6. Worker: Generate RSC payload
   '0:["$","div",null,{"dangerouslySetInnerHTML":{"__html":"<p>Hello</p>"}}]\n'
   '1:I["./Counter.js",{"default":"Counter"}]\n'
   '2:["$","@1",null,{"initial":5}]\n'
   ↓
7. Worker: Stream chunks to main thread
   postMessage({ type: 'rsc-chunk', chunk: '0:["$","div"...]\n' })
   postMessage({ type: 'rsc-chunk', chunk: '1:I["./Counter...]\n' })
   ↓
8. Main thread: Forward to browser
   - Wrap in HTML shell
   - Stream chunks as they arrive
   - No parsing/modification needed!
```

---

## RSC Payload Streaming

### Why RSC is Perfect for Workers

**RSC payload characteristics:**
- ✅ **Serializable** - It's text (line-delimited JSON-like format)
- ✅ **Streamable** - Can send line-by-line via postMessage
- ✅ **Self-contained** - Each line is independent
- ✅ **No parsing needed** - Main thread just forwards to browser

**Comparison with HTML streaming:**

```typescript
// HTML streaming (complex):
Worker → '<div><h1>Title</h1>'  // Partial HTML
       → '<p>Content</p></div>' // More partial HTML
Main   → Stitch together? Validate? Parse?

// RSC streaming (simple):
Worker → '0:["$","div",null,{...}]\n'  // Complete RSC line
       → '1:["$","h1",null,{...}]\n'   // Complete RSC line
Main   → Forward as-is to browser ✨
```

### Streaming Protocol

```typescript
// Worker sends chunks
self.postMessage({
  type: 'rsc-chunk',
  requestId: '123',
  chunk: '0:["$","div",null,{"children":"Hello"}]\n'
});

self.postMessage({
  type: 'rsc-chunk',
  requestId: '123',
  chunk: '1:I["./Button.js",{"default":"Button"}]\n'
});

self.postMessage({
  type: 'rsc-complete',
  requestId: '123'
});

// Main thread receives and forwards
worker.onmessage = (e) => {
  if (e.data.type === 'rsc-chunk') {
    responseStream.write(e.data.chunk);
  }
  if (e.data.type === 'rsc-complete') {
    responseStream.close();
  }
};
```

### Streaming Example

```
Main Thread                 Worker                      Browser
───────────                ────────                    ─────────
Send blocks ─────────────→ Receive
                           Render tree
                           Generate RSC
                           ↓
Receive chunk ←─────────── Send chunk 0
Write to stream ─────────────────────────────────────→ Parse chunk 0
                                                       Render partial
Receive chunk ←─────────── Send chunk 1
Write to stream ─────────────────────────────────────→ Parse chunk 1
                                                       Render more
Receive chunk ←─────────── Send chunk 2
Write to stream ─────────────────────────────────────→ Parse chunk 2
                                                       Complete!
Receive complete ←──────── Send complete
Close stream ────────────────────────────────────────→ Page done
```

---

## Implementation

### Phase 1: Main Thread (Current)

```typescript
// server/main.ts
import { renderToReadableStream } from 'react-dom/server';

async function handleRequest(req: Request) {
  // 1. Fetch from WordPress
  const post = await wpAPI.getPost(slug);

  // 2. Parse blocks
  const blocks = parseBlocks(post.content.rendered);

  // 3. Render in main thread
  const tree = blocks.map(block => walkBlockTree(block));

  // 4. Generate RSC stream
  const stream = await renderToReadableStream(
    <html>
      <body>{tree}</body>
    </html>
  );

  return new Response(stream);
}
```

### Phase 3: With Workers

```typescript
// server/main.ts
import { WorkerPool } from './worker-pool.ts';

const workerPool = new WorkerPool({
  workerScript: './renderer-worker.ts',
  poolSize: 4
});

async function handleRequest(req: Request) {
  // 1. Fetch from WordPress (main thread)
  const post = await wpAPI.getPost(slug);

  // 2. Parse blocks (main thread - fast)
  const blocks = parseBlocks(post.content.rendered);

  // 3. Dispatch to worker
  const requestId = crypto.randomUUID();
  const worker = workerPool.getAvailableWorker();

  // 4. Send to worker
  worker.postMessage({
    type: 'render',
    requestId,
    blocks,
    postId: post.id
  });

  // 5. Create response stream
  const { readable, writable } = new TransformStream();
  const writer = writable.getWriter();

  // 6. Write HTML shell
  await writer.write(`<!DOCTYPE html><html><head>...</head><body><div id="root">`);

  // 7. Forward RSC chunks from worker
  const messageHandler = async (e: MessageEvent) => {
    if (e.data.requestId !== requestId) return;

    if (e.data.type === 'rsc-chunk') {
      await writer.write(`<script>self.__next_f.push([1,"${e.data.chunk}"])</script>`);
    }

    if (e.data.type === 'rsc-complete') {
      await writer.write(`</div><script src="/client.js"></script></body></html>`);
      await writer.close();
      worker.removeEventListener('message', messageHandler);
      workerPool.releaseWorker(worker);
    }
  };

  worker.addEventListener('message', messageHandler);

  return new Response(readable, {
    headers: { 'Content-Type': 'text/html' }
  });
}
```

### Worker Implementation

```typescript
// server/renderer-worker.ts
import { renderToReadableStream } from 'react-dom/server';
import { walkBlockTree } from './block-renderer.ts';

// Override fetch for RPC pattern
globalThis.fetch = createFetchRPC();

self.onmessage = async (e: MessageEvent) => {
  if (e.data.type === 'render') {
    const { requestId, blocks, postId } = e.data;

    try {
      // Render tree (same code as Phase 1!)
      const tree = blocks.map(block => walkBlockTree(block));

      // Generate RSC payload
      const stream = await renderToReadableStream(
        <PostContext.Provider value={{ postId }}>
          {tree}
        </PostContext.Provider>
      );

      // Read stream and send chunks
      const reader = stream.getReader();
      const decoder = new TextDecoder();

      while (true) {
        const { done, value } = await reader.read();

        if (done) {
          self.postMessage({
            type: 'rsc-complete',
            requestId
          });
          break;
        }

        const chunk = decoder.decode(value, { stream: true });
        self.postMessage({
          type: 'rsc-chunk',
          requestId,
          chunk
        });
      }
    } catch (error) {
      self.postMessage({
        type: 'error',
        requestId,
        error: error.message
      });
    }
  }
};

// RPC fetch implementation
function createFetchRPC() {
  const pendingRequests = new Map();

  // Listen for responses from main thread
  self.addEventListener('message', (e) => {
    if (e.data.type === 'fetch-response') {
      const resolver = pendingRequests.get(e.data.fetchId);
      if (resolver) {
        resolver(e.data);
        pendingRequests.delete(e.data.fetchId);
      }
    }
  });

  return async (url: string, options?: RequestInit) => {
    const fetchId = crypto.randomUUID();

    // Send fetch request to main thread
    self.postMessage({
      type: 'fetch-request',
      fetchId,
      url: url.toString(),
      options
    });

    // Wait for response
    const response = await new Promise((resolve) => {
      pendingRequests.set(fetchId, resolve);
    });

    // Convert to Response object
    return new Response(response.body, {
      status: response.status,
      headers: response.headers
    });
  };
}
```

### Worker Pool

```typescript
// server/worker-pool.ts
export class WorkerPool {
  private workers: Worker[] = [];
  private available: Set<Worker> = new Set();
  private workerScript: string;
  private poolSize: number;

  constructor(options: { workerScript: string; poolSize: number }) {
    this.workerScript = options.workerScript;
    this.poolSize = options.poolSize;
    this.initialize();
  }

  private initialize() {
    for (let i = 0; i < this.poolSize; i++) {
      const worker = new Worker(this.workerScript, {
        type: 'module',
        deno: {
          permissions: {
            read: false,    // No file system
            write: false,   // No file system
            net: false,     // No network (use RPC instead)
            env: false,     // No environment access
          }
        }
      });

      this.workers.push(worker);
      this.available.add(worker);

      // Handle fetch requests from worker
      worker.addEventListener('message', (e) => {
        if (e.data.type === 'fetch-request') {
          this.handleFetchRequest(worker, e.data);
        }
      });
    }
  }

  private async handleFetchRequest(worker: Worker, data: any) {
    try {
      const response = await fetch(data.url, data.options);
      const body = await response.text();

      worker.postMessage({
        type: 'fetch-response',
        fetchId: data.fetchId,
        body,
        status: response.status,
        headers: Object.fromEntries(response.headers.entries())
      });
    } catch (error) {
      worker.postMessage({
        type: 'fetch-error',
        fetchId: data.fetchId,
        error: error.message
      });
    }
  }

  getAvailableWorker(): Worker {
    // Simple round-robin
    const worker = this.available.values().next().value || this.workers[0];
    this.available.delete(worker);
    return worker;
  }

  releaseWorker(worker: Worker) {
    this.available.add(worker);
  }

  terminate() {
    this.workers.forEach(w => w.terminate());
  }
}
```

---

## Migration Path

### Step 1: Extract Rendering Logic

**Before (Phase 1):**
```typescript
// Everything in main.ts
async function handleRequest(req: Request) {
  const post = await wpAPI.getPost(slug);
  const blocks = parseBlocks(post.content);
  const tree = blocks.map(walkBlockTree);  // Inline
  return renderToReadableStream(tree);
}
```

**After (Prep for Phase 3):**
```typescript
// server/block-renderer.ts (extracted)
export function renderBlocksToTree(blocks: Block[]): React.ReactElement[] {
  return blocks.map(block => walkBlockTree(block));
}

// server/main.ts
async function handleRequest(req: Request) {
  const post = await wpAPI.getPost(slug);
  const blocks = parseBlocks(post.content);
  const tree = renderBlocksToTree(blocks);  // Extracted
  return renderToReadableStream(tree);
}
```

Now `renderBlocksToTree()` can be imported in both main thread and worker!

### Step 2: Add Worker Option

```typescript
// server/main.ts
const USE_WORKERS = Deno.env.get('USE_WORKERS') === 'true';

async function handleRequest(req: Request) {
  const post = await wpAPI.getPost(slug);
  const blocks = parseBlocks(post.content);

  if (USE_WORKERS) {
    return await renderWithWorker(blocks);
  } else {
    return await renderInMainThread(blocks);
  }
}
```

**Test both paths side-by-side!**

### Step 3: Gradual Rollout

```typescript
// A/B test workers
const USE_WORKERS = Math.random() < 0.1;  // 10% of requests

// Or by user agent
const USE_WORKERS = req.headers.get('user-agent')?.includes('Chrome');

// Or by load
const USE_WORKERS = activeRequests > 10;
```

Validate worker path works before going all-in.

---

## Plugin Sandboxing

### Security Model

**Main threat:** Third-party plugin code running on server.

**Risks without sandboxing:**
- File system access (read secrets, credentials)
- Network access (exfiltrate data)
- Process access (spawn shells)
- Memory access (read other requests)

**Workers provide isolation:**

```typescript
new Worker('./plugin-block.ts', {
  type: 'module',
  deno: {
    permissions: {
      read: false,      // ❌ No file system
      write: false,     // ❌ No file system
      net: false,       // ❌ No network
      env: false,       // ❌ No env vars
      run: false,       // ❌ No subprocesses
      ffi: false,       // ❌ No FFI
      hrtime: false,    // ❌ No high-res timing
    }
  }
});
```

### Plugin Communication

```typescript
// Plugin block wants data
async function ThirdPartyBlock({ userId }) {
  // This fetch goes through RPC
  const user = await fetch(`/api/users/${userId}`).then(r => r.json());

  return <div>{user.name}</div>;
}

// Main thread controls what's allowed
worker.addEventListener('message', (e) => {
  if (e.data.type === 'fetch-request') {
    const url = new URL(e.data.url);

    // Whitelist allowed endpoints
    if (url.pathname.startsWith('/api/users/')) {
      // Allow
      const response = await fetch(e.data.url);
      worker.postMessage({ type: 'fetch-response', ... });
    } else {
      // Deny
      worker.postMessage({
        type: 'fetch-error',
        error: 'Access denied'
      });
    }
  }
});
```

### Crash Isolation

```typescript
worker.addEventListener('error', (error) => {
  console.error('Worker crashed:', error);

  // Worker is dead, but main thread is fine!
  // Respond with error page
  respondWithError(requestId, 'Block rendering failed');

  // Spawn new worker to replace dead one
  workerPool.replaceWorker(worker);
});
```

**Main thread stays healthy even if plugin crashes!**

---

## Performance Characteristics

### Latency Comparison

**Main thread (Phase 1):**
```
Request → Fetch WP (80ms) → Parse (5ms) → Render (50ms) → Stream (20ms)
Total: 155ms
Throughput: 1 request / 155ms = ~6.5 req/sec/core
```

**Workers (Phase 3):**
```
Request → Fetch WP (80ms) → Parse (5ms) → Dispatch (1ms)
Main thread free after 86ms!

Worker → Render (50ms) → Stream (20ms)
Total: 156ms (same latency)
But main thread available after 86ms!

Throughput: Limited by worker pool size
4 workers = ~25 req/sec/core (4x improvement!)
```

### Memory Usage

**Main thread:**
- Single V8 isolate
- Memory: ~50MB baseline

**Workers:**
- 4 workers = 4 V8 isolates
- Memory: ~50MB + (4 × 20MB) = ~130MB
- Worth it for throughput!

### When Workers Help

**Workers shine when:**
- ✅ High concurrency (>10 req/sec)
- ✅ Long render times (>50ms)
- ✅ CPU-bound rendering
- ✅ Need plugin sandboxing

**Workers don't help when:**
- ❌ Low traffic (<1 req/sec)
- ❌ Fast renders (<20ms)
- ❌ I/O-bound (most time in fetch)
- ❌ Memory constrained

### Benchmark Example

```typescript
// Load test with 100 concurrent requests

// Main thread:
// Average latency: 2500ms (queuing!)
// Throughput: 40 req/sec
// 95th percentile: 4800ms

// Workers (4 workers):
// Average latency: 180ms
// Throughput: 200 req/sec (5x improvement!)
// 95th percentile: 350ms (13x improvement!)
```

---

## When to Add Workers

### Decision Criteria

**Add workers if:**

1. **Main thread blocking measured**
   ```bash
   # Profile main thread
   deno run --inspect server/main.ts

   # Look for:
   # - Render time > 50ms
   # - Request queuing
   # - High CPU in main thread
   ```

2. **Need plugin sandboxing**
   - Running third-party block code
   - Security requirements
   - Crash isolation needed

3. **Traffic justifies complexity**
   - >10 req/sec sustained
   - Expecting growth
   - Multiple cores available

4. **Have measured baseline**
   - Know Phase 1 performance
   - Identified bottlenecks
   - Have real traffic patterns

**Don't add workers if:**

1. **Main thread is fast enough**
   - Render time <20ms
   - Low traffic
   - Good latency

2. **No security requirements**
   - Only first-party blocks
   - Trusted code only

3. **Memory constrained**
   - Single core machine
   - Limited RAM (<512MB)

4. **Complexity not justified**
   - POC/prototype phase
   - Small scale deployment

### Recommended Approach

```
Phase 1: Main Thread (Now)
├─ Build RSC + Gutenberg renderer
├─ Prove concept works
├─ Measure baseline performance
└─ Launch with real traffic

↓ (Measure for 1-2 weeks)

Phase 2: Optimize If Needed
├─ Is main thread blocking? (profiling)
├─ Is latency acceptable? (monitoring)
└─ Do we need sandboxing? (requirements)

↓ (If yes to any)

Phase 3: Add Workers
├─ Extract rendering logic
├─ Implement worker pool
├─ A/B test workers vs main
├─ Gradual rollout
└─ Monitor improvements
```

---

## Summary

### Key Points

1. **Workers solve two problems:**
   - Non-blocking main thread (performance)
   - Plugin sandboxing (security)

2. **RSC makes workers easy:**
   - RSC payload is serializable
   - Can stream via postMessage
   - Main thread just forwards to browser

3. **Start without workers:**
   - Prove Phase 1 first
   - Measure actual performance
   - Add workers if justified

4. **Same rendering logic:**
   - `walkBlockTree()` works in both
   - Easy to extract and move
   - No rewrite needed

5. **Add when needed:**
   - Based on measurements
   - When traffic justifies
   - When security requires

### The Beautiful Part

**Phase 1 code moves to worker almost unchanged:**

```typescript
// Phase 1 (main thread)
const tree = blocks.map(walkBlockTree);
return renderToReadableStream(tree);

// Phase 3 (worker)
const tree = blocks.map(walkBlockTree);  // Same!
return renderToReadableStream(tree);     // Same!
```

**The architecture stays clean** - workers are an optimization, not a rewrite!

---

**Document Version:** 1.0
**Last Updated:** 2025-10-31
**Status:** Future phase - design document
**Next Review:** After Phase 1 is proven

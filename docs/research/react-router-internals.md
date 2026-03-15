# React Router RSC Vite Plugin Architecture

**Created**: 2025-11-08
**Status**: Technical Deep Dive

---

## Executive Summary

React Router's RSC implementation uses **Vite + @vitejs/plugin-rsc**, not webpack like Next.js. This document explains the complete bundling architecture, how server/client code splitting works, and practical implications for the blocks-rsc project.

### Key Findings

1. **Build Tool**: Vite 6+ (not webpack)
2. **RSC Plugin**: `@vitejs/plugin-rsc` v0.4.30 (official Vite plugin)
3. **Architecture**: Three separate build environments (client, rsc, ssr)
4. **Code Splitting**: Virtual modules with query parameters
5. **Export Filtering**: Babel AST manipulation
6. **Performance**: Faster than webpack (ESM dev server, instant HMR)

---

## Table of Contents

1. [Build Tool Stack](#build-tool-stack)
2. [Three-Environment Architecture](#three-environment-architecture)
3. [Server/Client Code Splitting](#serverclient-code-splitting)
4. [Virtual Module Transformation](#virtual-module-transformation)
5. ["use client" Directive Handling](#use-client-directive-handling)
6. [Complete Build Flow](#complete-build-flow)
7. [Module Resolution](#module-resolution)
8. [Comparison with Next.js](#comparison-with-nextjs)
9. [Practical Implications](#practical-implications)
10. [File References](#file-references)

---

## Build Tool Stack

### Primary Tools

**Vite 6+** - Core bundler
- Uses Rollup internally for production builds
- ESM dev server (no bundling in development)
- Hot Module Replacement (HMR)
- Plugin-based architecture

**@vitejs/plugin-rsc v0.4.30** - Official RSC plugin
- Handles RSC protocol serialization
- Creates client references for "use client" components
- Manages module graph splitting
- Environment-specific builds

**Babel** - Code transformation
- `@babel/core`, `@babel/parser`, `@babel/traverse`, `@babel/generator`
- Export stripping via AST manipulation
- Dead code elimination
- `react-refresh/babel` for HMR

**Supporting Tools**
- `es-module-lexer` - Fast export parsing
- `babel-dead-code-elimination` - Remove unused code

### What's NOT Used

- ❌ Webpack
- ❌ webpack React Server plugin
- ❌ esbuild for bundling (only used for Vite's optimizeDeps)

**Key Evidence:**
```json
// packages/react-router-dev/package.json (lines 108, 122)
{
  "peerDependencies": {
    "@vitejs/plugin-rsc": "^0.4.30",
    "vite": "^6.0.0"
  }
}
```

---

## Three-Environment Architecture

React Router creates **three separate build environments**, each with its own bundle and configuration.

### Environment Configuration

**File**: `packages/react-router-dev/vite/rsc/plugin.ts` (lines 157-209)

```typescript
environments: {
  client: {
    build: {
      rollupOptions: {
        input: { index: defaultEntries.client }
      },
      outDir: join(config.buildDirectory, "client")
    }
  },

  rsc: {
    build: {
      rollupOptions: {
        input: { index: defaultEntries.rsc }
      },
      outDir: join(config.buildDirectory, "server")
    }
  },

  ssr: {
    build: {
      rollupOptions: {
        input: { index: defaultEntries.ssr }
      },
      outDir: join(config.buildDirectory, "server/__ssr_build")
    }
  }
}
```

### Default Entry Points

**File**: `packages/react-router-dev/vite/rsc/plugin.ts` (lines 599-611)

**1. Client Entry** - `entry.client.tsx`
- Location: `packages/react-router-dev/config/default-rsc-entries/entry.client.tsx`
- Purpose: Browser hydration
- Exports: `RSCHydratedRouter` component
- Output: `build/client/assets/entry.client-[hash].js`

```typescript
import { RSCHydratedRouter } from "@react-router/react-router/dom/rsc";
import { hydrateRoot } from "react-dom/client";

hydrateRoot(document, <RSCHydratedRouter />);
```

**2. RSC Entry** - `entry.rsc.tsx`
- Location: `packages/react-router-dev/config/default-rsc-entries/entry.rsc.tsx`
- Purpose: Generate RSC payloads on server
- Exports: `matchRSCServerRequest` handler
- Output: `build/server/index.js`

```typescript
import { matchRSCServerRequest } from "@react-router/react-router/node/rsc";

export default async function handler(request: Request) {
  return matchRSCServerRequest(request, {
    routes: /* ... */,
    loadServerAction: /* ... */,
  });
}
```

**3. SSR Entry** - `entry.ssr.tsx`
- Location: `packages/react-router-dev/config/default-rsc-entries/entry.ssr.tsx`
- Purpose: Generate initial HTML with embedded RSC data
- Exports: `routeRSCServerRequest` handler
- Output: `build/server/__ssr_build/index.js`

```typescript
import { routeRSCServerRequest } from "@react-router/react-router/node/rsc";

export default async function handler(request: Request) {
  return routeRSCServerRequest(request, {
    routes: /* ... */,
    fetchServer: /* call RSC entry */,
  });
}
```

### Why Three Environments?

**Client**:
- Runs in browser
- Only includes client components and hydration code
- No server code (loaders, actions, server components)

**RSC**:
- Runs on server
- Generates RSC payloads (React Flight protocol)
- Includes server components and loaders
- Has client component *references* (not full code)

**SSR**:
- Runs on server
- Generates initial HTML
- Calls RSC environment to get payload
- Injects RSC data into HTML for hydration

**Why separate RSC and SSR?**
- RSC environment has `"react-server"` resolve condition
- SSR environment has `"node"` resolve condition
- Different React exports for each (react-dom/server vs react-server-dom-webpack)

---

## Server/Client Code Splitting

### Export Classification

React Router automatically classifies exports as server-only or client-only.

**File**: `packages/react-router-dev/vite/rsc/virtual-route-modules.ts` (lines 6-84)

**Server-Only Exports** (never sent to client):
```typescript
const serverOnlyExports = [
  "ServerComponent",  // Server Component variant
  "loader",           // Data loading function
  "action",           // Form action handler
  "middleware",       // Route middleware
  "headers",          // HTTP headers
];
```

**Client Exports** (sent to browser):
```typescript
const clientExports = [
  "default",           // Main component (hydrates)
  "ErrorBoundary",     // Error UI
  "HydrateFallback",   // Loading UI during hydration
  "Layout",            // Layout wrapper
  "clientAction",      // Client-side action
  "clientLoader",      // Client-side loader
  "clientMiddleware",  // Client-side middleware
  "handle",            // Route metadata
  "meta",              // <meta> tags
  "links",             // <link> tags
  "shouldRevalidate",  // Revalidation logic
];
```

### Split Mechanism: Virtual Modules with Query Parameters

**Key Innovation**: React Router doesn't physically split files. Instead, it uses **Vite's transform hook** to create virtual module variants via query strings.

**File**: `packages/react-router-dev/vite/rsc/virtual-route-modules.ts` (lines 95-136)

When a route file is imported:

```typescript
// Original file
import * as route from "./app/routes/post.tsx";

// Becomes three virtual imports
import * as baseModule from "./app/routes/post.tsx?route-module";
import * as serverModule from "./app/routes/post.tsx?server-route-module";
import * as clientModule from "./app/routes/post.tsx?client-route-module";
```

**Base Module** (`?route-module`):
- Orchestrates exports
- Imports from server and client modules
- Re-exports appropriate members

**Server Module** (`?server-route-module`):
- Contains server-only exports
- Client exports are removed via Babel

**Client Module** (`?client-route-module`):
- Contains client exports
- Server-only exports are removed via Babel
- Automatically gets `"use client"` directive prepended

### Example Transformation

**Original Route File**:
```typescript
// app/routes/post.tsx

export async function loader({ params }: LoaderArgs) {
  const post = await db.posts.findOne({ slug: params.slug });
  return { post };
}

export default function Post({ loaderData }: ComponentProps) {
  return <div>{loaderData.post.title}</div>;
}

export function ErrorBoundary({ error }: ErrorBoundaryProps) {
  return <div>Error: {error.message}</div>;
}
```

**Base Module** (`post.tsx?route-module`):
```typescript
// Generated by virtual-route-modules.ts

// Import from specialized modules
import { loader } from "./post.tsx?server-route-module";
import { default as Post } from "./post.tsx?client-route-module";
import { ErrorBoundary } from "./post.tsx?client-route-module";

// Re-export
export { loader, Post as default, ErrorBoundary };
```

**Server Module** (`post.tsx?server-route-module`):
```typescript
// Generated by remove-exports.ts

export async function loader({ params }: LoaderArgs) {
  const post = await db.posts.findOne({ slug: params.slug });
  return { post };
}

// default and ErrorBoundary removed by Babel
```

**Client Module** (`post.tsx?client-route-module`):
```typescript
// Generated by remove-exports.ts + directive injection

"use client"; // Automatically prepended

// loader removed by Babel

export default function Post({ loaderData }: ComponentProps) {
  return <div>{loaderData.post.title}</div>;
}

export function ErrorBoundary({ error }: ErrorBoundaryProps) {
  return <div>Error: {error.message}</div>;
}
```

### Environment-Specific Builds

**File**: `packages/react-router-dev/vite/rsc/plugin.ts` (lines 355-367)

Vite's transform hook detects the environment:

```typescript
transform(code, id, options) {
  const viteEnvironment = options?.environment;

  if (!viteEnvironment) return null;

  // Check if this is a route module request
  if (id.includes("?route-module")) {
    // Generate appropriate variant based on environment
    return generateRouteModule({
      code,
      id,
      isRSCEnvironment: hasReactServerCondition(viteEnvironment),
      isClientEnvironment: viteEnvironment.name === "client",
    });
  }
}
```

**Environment Detection** (lines 89-91):
```typescript
function hasReactServerCondition(viteEnvironment: Vite.Environment) {
  return viteEnvironment.config.resolve.conditions.includes("react-server");
}
```

**Result**:
- **Client build**: Only imports `?client-route-module` variants
- **RSC build**: Imports both, but only uses appropriate exports
- **SSR build**: Similar to RSC but different React exports

---

## Virtual Module Transformation

### Detailed Transformation Logic

**File**: `packages/react-router-dev/vite/rsc/virtual-route-modules.ts` (lines 138-295)

The plugin uses **Babel AST manipulation** to analyze and transform code:

#### Step 1: Parse Code to AST

```typescript
import { parse } from "@babel/parser";
import traverse from "@babel/traverse";
import generate from "@babel/generator";

const ast = parse(code, {
  sourceType: "module",
  plugins: ["typescript", "jsx"],
});
```

#### Step 2: Detect Exports

```typescript
const detectedExports = new Set<string>();

traverse(ast, {
  ExportNamedDeclaration(path) {
    // export function loader() { ... }
    if (path.node.declaration?.type === "FunctionDeclaration") {
      detectedExports.add(path.node.declaration.id.name);
    }
  },
  ExportDefaultDeclaration(path) {
    detectedExports.add("default");
  },
});
```

#### Step 3: Classify Route Type

```typescript
const hasServerComponent = detectedExports.has("ServerComponent");
const isServerFirstRoute = hasServerComponent;
```

**Server-First Route**: Has `ServerComponent` export
- Server components render on server
- Client components are children (hole-in-the-middle)

**Client Route**: No `ServerComponent` export
- Default component is client component
- Loaders/actions still run on server

#### Step 4: Generate Base Module

**For Server-First Routes** (lines 138-208):

```typescript
// Import client non-component exports
import {
  clientAction,
  clientLoader,
  meta,
  links,
  handle,
  shouldRevalidate
} from "./route.tsx?client-route-module";

// Import server components (with CSS injection)
import {
  ServerComponent,
  ErrorBoundary,
  HydrateFallback,
  Layout
} from "./route.tsx?server-route-module";

// Import server-only exports
import {
  loader,
  action,
  headers,
  middleware
} from "./route.tsx?server-route-module";

// Re-export all
export {
  ServerComponent as default,
  ErrorBoundary,
  // ... etc
};
```

**For Client Routes** (lines 253-295):

```typescript
// Import client exports
import {
  default as Component,
  ErrorBoundary,
  HydrateFallback,
  Layout,
  clientAction,
  clientLoader,
  // ... etc
} from "./route.tsx?client-route-module";

// Import server-only exports
import {
  loader,
  action,
  headers,
  middleware
} from "./route.tsx?server-route-module";

// Re-export all
export {
  Component as default,
  ErrorBoundary,
  // ... etc
};
```

#### Step 5: CSS Injection for Server Components

**File**: `packages/react-router-dev/vite/rsc/virtual-route-modules.ts` (lines 184-203)

Server components need to inject their CSS on the server:

```typescript
// Wrap server component with CSS injection
import { injectComponentStyles } from "react-router/dom/ssr";

// Original:
import { ServerComponent } from "./route.tsx?server-route-module";

// Becomes:
function WrappedServerComponent(props) {
  injectComponentStyles("./route.tsx");
  return <ServerComponent {...props} />;
}

export { WrappedServerComponent as default };
```

---

## "use client" Directive Handling

### Multiple Layers of Processing

#### 1. Rollup Warning Suppression

**File**: `packages/react-router-dev/vite/rsc/plugin.ts` (lines 215-220)

```typescript
onwarn(warning, defaultHandler) {
  // Suppress Rollup warnings about "use client" directives
  if (
    warning.code === "MODULE_LEVEL_DIRECTIVE" &&
    (warning.message.includes("use client") ||
     warning.message.includes("use server"))
  ) {
    return; // Suppress
  }

  defaultHandler(warning);
}
```

Rollup doesn't understand `"use client"` and would warn about it. React Router suppresses these warnings.

#### 2. Automatic Directive Injection

**File**: `packages/react-router-dev/vite/rsc/virtual-route-modules.ts` (line 276)

Client route modules automatically get `"use client"` prepended:

```typescript
// After generating code
generatorResult.code = '"use client";' + generatorResult.code;
```

**Why?**
- Client route components (the `default` export) need to hydrate
- They must be marked as client components
- Automatic injection ensures this happens

#### 3. @vitejs/plugin-rsc Processing

The official Vite RSC plugin handles the actual "use client" boundary creation:

**How it works:**

```typescript
// Original file with "use client"
// app/blocks/client/Counter.tsx
"use client";

export function Counter() {
  const [count, setCount] = useState(0);
  return <button onClick={() => setCount(count + 1)}>{count}</button>;
}
```

**In RSC environment (server):**
```typescript
// @vitejs/plugin-rsc creates a client reference
export const Counter = createClientReference("Counter", "./Counter.tsx");
```

**In Client environment (browser):**
```typescript
// Full component code
"use client";
export function Counter() {
  const [count, setCount] = useState(0);
  return <button onClick={() => setCount(count + 1)}>{count}</button>;
}
```

**In SSR environment (server):**
```typescript
// Temporary component for SSR
export function Counter() {
  return <div>/* Placeholder for SSR */</div>;
}
```

#### 4. Manual "use client" Files

For custom client components:

```typescript
// app/blocks/client/Tabs.tsx
"use client";

import { useState } from "react";

export function Tabs({ children }: { children: ReactNode }) {
  const [active, setActive] = useState(0);
  return (
    <div>
      {/* Tab UI */}
      {Children.toArray(children)[active]}
    </div>
  );
}
```

**Server can import this:**
```typescript
// app/routes/post.tsx (Server Component)
import { Tabs } from "~/blocks/client/Tabs";

export default function Post() {
  return (
    <Tabs>
      <ServerComponent1 />  {/* Server Component child! */}
      <ServerComponent2 />
    </Tabs>
  );
}
```

**What happens:**
- Server imports a **client reference** (not the actual component)
- Client reference is serializable in RSC payload
- Client bundle includes the full `Tabs` component
- Children are Server Components (rendered before passing to Tabs)

This is the **"hole-in-the-middle" pattern** working!

---

## Complete Build Flow

### Development Mode

**1. Start Dev Server**
```bash
npm run dev
# or
vite dev
```

**2. Vite Starts Three Dev Servers (Environments)**
- Client environment: http://localhost:5173
- RSC environment: Internal (not exposed)
- SSR environment: Internal (not exposed)

**3. Request Handling**

```
Browser Request: GET /posts/hello-world
    ↓
Vite SSR Dev Server
    ↓
entry.ssr.tsx (SSR environment)
    ↓
Calls RSC environment via internal API
    ↓
entry.rsc.tsx (RSC environment)
    ↓
Generates RSC payload
    ↓
Back to SSR: Renders to HTML
    ↓
Injects RSC payload into HTML
    ↓
Returns HTML to browser
    ↓
Browser loads client.js
    ↓
Hydration (client environment)
```

**4. Hot Module Replacement (HMR)**

When you edit a file:

```
File Change: app/routes/post.tsx
    ↓
Vite detects change
    ↓
Invalidate module in all three environments
    ↓
Re-transform with query params (?route-module, etc.)
    ↓
Send HMR update to browser
    ↓
React Refresh updates component (no full reload)
```

**Speed**: Instant (no bundling, serves source files directly)

### Production Build

**File**: `packages/react-router-dev/vite/build.ts` (lines 69-132)

**1. Run Build Command**
```bash
npm run build
# or
vite build
```

**2. Plugin Detection**

```typescript
// Check for @vitejs/plugin-rsc
const hasRSCPlugin = config.plugins.some(
  (p) => p.name === "vite-plugin-rsc"
);

if (!hasRSCPlugin) {
  throw new Error("Missing @vitejs/plugin-rsc");
}
```

**3. Multi-Environment Build**

React Router runs **three separate Vite builds**:

```typescript
// Build all environments in parallel
await Promise.all([
  // Client build
  vite.build({
    configFile: false,
    environments: {
      client: clientEnvConfig,
    },
  }),

  // RSC build
  vite.build({
    configFile: false,
    environments: {
      rsc: rscEnvConfig,
    },
  }),

  // SSR build
  vite.build({
    configFile: false,
    environments: {
      ssr: ssrEnvConfig,
    },
  }),
]);
```

**4. For Each Environment**

**A. Client Build:**
```
entry.client.tsx
    ↓
Vite transform hook
    ↓
Routes import with ?route-module
    ↓
Client variant selected (?client-route-module)
    ↓
Babel removes server exports
    ↓
"use client" prepended
    ↓
Rollup bundles
    ↓
Code splitting (per route)
    ↓
Output: build/client/assets/*.js
```

**B. RSC Build:**
```
entry.rsc.tsx
    ↓
Vite transform hook
    ↓
Routes import with ?route-module
    ↓
Server variant selected (?server-route-module)
    ↓
Babel removes client component code
    ↓
@vitejs/plugin-rsc creates client references
    ↓
Rollup bundles
    ↓
Output: build/server/index.js
```

**C. SSR Build:**
```
entry.ssr.tsx
    ↓
Similar to RSC build
    ↓
But different React exports (react-dom/server)
    ↓
Output: build/server/__ssr_build/index.js
```

**5. Asset Manifest Generation**

React Router generates manifests for:
- Client assets (for preloading)
- Route chunks (for code splitting)
- CSS files (for injection)

**6. Build Output**

```
build/
├── client/
│   ├── index.html
│   └── assets/
│       ├── entry.client-abc123.js
│       ├── routes/
│       │   ├── post-def456.js
│       │   └── home-ghi789.js
│       ├── blocks/
│       │   ├── Counter-jkl012.js
│       │   └── Tabs-mno345.js
│       └── styles-pqr678.css
│
└── server/
    ├── index.js                    # RSC entry
    ├── __ssr_build/
    │   └── index.js                # SSR entry
    └── assets/
        ├── routes/
        │   ├── post-stu901.js
        │   └── home-vwx234.js
        └── blocks/
            ├── paragraph-yza567.js
            └── heading-bcd890.js
```

---

## Module Resolution

### Environment-Specific Resolve Conditions

Each environment has different `resolve.conditions`, which affects how Node's `exports` field in package.json is resolved.

**File**: `packages/react-router-dev/vite/rsc/plugin.ts` (lines 157-209)

**RSC Environment:**
```typescript
resolve: {
  conditions: ["react-server", "module", "import", "default"]
}
```

**SSR Environment:**
```typescript
resolve: {
  conditions: ["node", "module", "import", "default"]
}
```

**Client Environment:**
```typescript
resolve: {
  conditions: ["browser", "module", "import", "default"]
}
```

### How This Works

**Example: react-dom package.json**

```json
{
  "exports": {
    "./server": {
      "react-server": "./server.react-server.js",
      "default": "./server.node.js"
    },
    "./client": {
      "browser": "./client.js",
      "default": null
    }
  }
}
```

**When you write:**
```typescript
import { renderToReadableStream } from "react-dom/server";
```

**In RSC environment:**
- Resolves to `react-dom/server.react-server.js`
- This exports `renderToReadableStream` for RSC payloads

**In SSR environment:**
- Resolves to `react-dom/server.node.js`
- This exports `renderToReadableStream` for HTML

**Different code, same import!** This is how React can have different behaviors in different environments.

### Custom Condition Examples

You can use this for your own packages:

```json
// packages/blocks/package.json
{
  "exports": {
    "./paragraph": {
      "react-server": "./server/paragraph.js",  // Server Component
      "default": "./client/paragraph.js"         // Client Component
    }
  }
}
```

**Import:**
```typescript
import { Paragraph } from "@blocks/paragraph";
```

**In RSC environment:** Server Component
**In Client environment:** Client Component

(Though React Router's virtual modules make this pattern less necessary)

---

## Comparison with Next.js

### Architecture Differences

| Aspect | Next.js | React Router |
|--------|---------|--------------|
| **Build Tool** | Webpack 5 | Vite 6 |
| **RSC Plugin** | webpack RSC plugin | @vitejs/plugin-rsc |
| **Dev Server** | webpack-dev-server | Vite dev server (ESM) |
| **Bundling** | Always bundles | No bundling in dev |
| **HMR** | webpack HMR | Vite HMR (faster) |
| **Code Splitting** | Webpack loaders | Vite transform hooks + query params |
| **Export Filtering** | Webpack tree-shaking | Babel AST manipulation |
| **Environments** | 2 (server/client) | 3 (rsc/ssr/client) |
| **Build Speed** | Slower (webpack) | Faster (Vite/Rollup) |
| **Dev Startup** | ~5-10s | ~1-2s |
| **Config** | next.config.js | vite.config.ts |

### Performance Comparison

**Development:**

| Metric | Next.js | React Router |
|--------|---------|--------------|
| Cold Start | 5-10s | 1-2s |
| HMR Update | 200-500ms | 50-200ms |
| Memory Usage | Higher | Lower |

**Production Build:**

| Metric | Next.js | React Router |
|--------|---------|--------------|
| Build Time | Slower | Faster |
| Bundle Size | Similar | Similar |
| Optimization | Mature | Growing |

### Code Splitting Approach

**Next.js (webpack):**
```javascript
// webpack.config.js
module: {
  rules: [
    {
      test: /\.tsx?$/,
      use: [
        {
          loader: 'next-swc-loader',
          options: {
            isServer: true,
            // ... removes client code
          }
        }
      ]
    }
  ]
}
```

**React Router (Vite):**
```typescript
// vite.config.ts
export default {
  plugins: [
    reactRouter(), // Uses transform hooks
    rsc(),
  ]
}

// Transform hook
transform(code, id, options) {
  if (id.includes("?server-route-module")) {
    return stripClientExports(code);
  }
  if (id.includes("?client-route-module")) {
    return stripServerExports(code);
  }
}
```

**Key Difference:**
- Next.js: Loaders modify code during compilation
- React Router: Transform hooks create virtual variants

### Directive Handling

**Next.js:**
- Scans for `"use client"` during build
- Creates boundaries with webpack
- Client references via webpack module system

**React Router:**
- Uses `@vitejs/plugin-rsc` for directive detection
- Client references via Vite's module graph
- Automatic `"use client"` injection for route components

---

## Practical Implications

### For blocks-rsc Project

#### 1. Block Components Work Seamlessly

**Server Component (Static Block):**
```typescript
// app/blocks/core/paragraph.tsx
// No "use client" = Server Component by default

export function CoreParagraph({ innerHTML }: CoreParagraphProps) {
  return (
    <p
      className="wp-block-paragraph"
      dangerouslySetInnerHTML={{ __html: innerHTML }}
    />
  );
}
```

**What happens:**
- ✅ Included in RSC bundle
- ✅ Rendered on server
- ✅ **0kb sent to client**
- ✅ No Babel configuration needed

**Client Component (Interactive Block):**
```typescript
// app/blocks/client/counter.tsx
"use client";

import { useState } from "react";

export function Counter({ initial = 0 }: CounterProps) {
  const [count, setCount] = useState(initial);

  return (
    <button onClick={() => setCount(count + 1)}>
      Count: {count}
    </button>
  );
}
```

**What happens:**
- ✅ `@vitejs/plugin-rsc` detects `"use client"`
- ✅ Creates client reference for server imports
- ✅ Full code in client bundle only
- ✅ Hydrates on client automatically

#### 2. Loaders are Automatically Server-Only

```typescript
// app/routes/posts.$slug.tsx

export async function loader({ params }: Route.LoaderArgs) {
  // This code NEVER goes to client bundle
  const post = await wpAPI.getPost(params.slug);

  // Can use secrets, database connections, etc.
  const user = await db.users.findOne({ email: post.author });

  return { post, user };
}

export default function Post({ loaderData }: Route.ComponentProps) {
  // This component goes to client (with "use client" auto-added)
  return <div>{loaderData.post.title}</div>;
}
```

**What Babel does:**
- Client bundle: `loader` export is completely removed
- Server bundle: `loader` is included, `default` becomes client reference

#### 3. Nested Blocks (Hole-in-the-Middle) Works Perfectly

```typescript
// app/blocks/client/tabs.tsx
"use client";

export function Tabs({ children }: { children: ReactNode }) {
  const [active, setActive] = useState(0);
  return (
    <div className="tabs">
      <nav>
        {/* Tab buttons */}
      </nav>
      <div className="content">
        {Children.toArray(children)[active]}
      </div>
    </div>
  );
}

// app/routes/post.tsx (Server Component)
import { Tabs } from "~/blocks/client/tabs";
import { CoreParagraph } from "~/blocks/core/paragraph";
import { UserProfile } from "~/blocks/server/user-profile";

export default function Post() {
  return (
    <article>
      <Tabs>
        {/* These are Server Components! */}
        <CoreParagraph innerHTML="<p>Tab 1</p>" />
        <UserProfile userId="123" />
      </Tabs>
    </article>
  );
}
```

**What happens:**
1. Server renders `CoreParagraph` and `UserProfile`
2. Passes rendered elements as `children` to `Tabs`
3. `Tabs` is a client reference on server
4. RSC payload includes rendered children
5. Client hydrates `Tabs` with pre-rendered children
6. Result: Interactive tabs with 0kb server component children ✅

#### 4. No Build Configuration Needed

**vite.config.ts:**
```typescript
import { reactRouter } from "@react-router/dev/vite";
import rsc from "@vitejs/plugin-rsc";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [
    reactRouter(), // That's it!
    rsc(),
  ],
});
```

**No need to configure:**
- ❌ Webpack loaders
- ❌ Babel presets (handled internally)
- ❌ Code splitting rules
- ❌ Environment-specific builds

**It just works!**

#### 5. Fast Development Experience

**Cold start:**
```bash
npm run dev
# Server ready in ~1-2s
```

**Hot Module Replacement:**
```
Edit app/blocks/core/paragraph.tsx
    ↓
Vite detects change (~10ms)
    ↓
Re-transform module (~20ms)
    ↓
Send HMR update to browser (~30ms)
    ↓
React Refresh updates component (~40ms)
    ↓
Total: ~100ms ✨
```

**vs Next.js webpack:** ~300-500ms for HMR

#### 6. TypeScript Support

React Router's Vite plugin generates TypeScript types for routes:

```typescript
// app/routes/posts.$slug.tsx
import type { Route } from "./+types/posts.$slug";

export async function loader({ params }: Route.LoaderArgs) {
  // params.slug is typed!
  return { post: await wpAPI.getPost(params.slug) };
}

export default function Post({ loaderData }: Route.ComponentProps) {
  // loaderData.post is typed!
  return <h1>{loaderData.post.title}</h1>;
}
```

**Generated type file:**
```typescript
// app/routes/+types/posts.$slug.ts
export type LoaderArgs = {
  params: { slug: string };
};

export type ComponentProps = {
  loaderData: { post: Post };
};
```

---

## File References

### Core Plugin Implementation

**Main Plugin**: `packages/react-router-dev/vite/rsc/plugin.ts`
- Lines 32-557: Plugin implementation
- Lines 157-209: Three-environment configuration
- Lines 215-220: Rollup warning suppression
- Lines 355-367: Transform hook (module variant routing)
- Lines 599-611: Default entry points

**Virtual Route Modules**: `packages/react-router-dev/vite/rsc/virtual-route-modules.ts`
- Lines 6-84: Export classification constants
- Lines 89-91: Environment detection
- Lines 95-136: Main transformation entry point
- Lines 138-208: Server-first route transformation
- Lines 253-295: Client route transformation with "use client" injection

**Export Removal**: `packages/react-router-dev/vite/remove-exports.ts`
- Lines 9-159: Babel AST manipulation for export stripping
- Lines 156-158: Dead code elimination

**Build Orchestration**: `packages/react-router-dev/vite/build.ts`
- Lines 60-66: RSC plugin detection
- Lines 69-132: Multi-environment build process

### Default Entry Points

**Client Entry**: `packages/react-router-dev/config/default-rsc-entries/entry.client.tsx`
- RSC hydration setup
- Browser-side router initialization

**RSC Entry**: `packages/react-router-dev/config/default-rsc-entries/entry.rsc.tsx`
- Server-side RSC payload generation
- Route matching and rendering

**SSR Entry**: `packages/react-router-dev/config/default-rsc-entries/entry.ssr.tsx`
- Initial HTML generation
- RSC payload embedding

### Package Configuration

**Package JSON**: `packages/react-router-dev/package.json`
- Lines 108, 122: `@vitejs/plugin-rsc` peer dependency
- Lines 23-30: Babel dependencies for transformation

### Example Configurations

**Playground Config**: `playground/rsc-vite-framework/vite.config.ts`
- Lines 1-14: Example Vite config with RSC plugin usage

**Routes Config**: `playground/rsc-vite-framework/react-router.config.ts`
- Example route configuration

---

## Summary

React Router's RSC implementation is **Vite-native**, not webpack-based:

### Key Characteristics

1. **Vite + @vitejs/plugin-rsc** - Official Vite RSC plugin
2. **Three environments** - Client, RSC, SSR with separate bundles
3. **Virtual modules** - Query parameters for code splitting
4. **Babel AST** - Export stripping and transformation
5. **Automatic "use client"** - Injected for route components
6. **Environment conditions** - Different React exports per environment
7. **Fast dev experience** - ESM dev server, instant HMR

### Benefits for blocks-rsc

- ✅ **No build config** - Works out of the box
- ✅ **Fast development** - ~100ms HMR updates
- ✅ **Automatic splitting** - Server/client code separated automatically
- ✅ **Type safety** - Generated TypeScript types
- ✅ **Clean patterns** - Just write components, it handles the rest

### The Mental Model

**You write:**
```typescript
// Server Component (no directive)
export function CoreParagraph({ innerHTML }) {
  return <p dangerouslySetInnerHTML={{ __html: innerHTML }} />;
}

// Client Component (with directive)
"use client";
export function Counter() {
  const [count, setCount] = useState(0);
  return <button onClick={() => setCount(count + 1)}>{count}</button>;
}

// Route with loader
export async function loader() {
  return { data: await fetchData() };
}

export default function Route({ loaderData }) {
  return <div>{loaderData.data}</div>;
}
```

**React Router + Vite:**
- ✅ Detects exports and directives
- ✅ Creates three bundle variants
- ✅ Strips inappropriate code
- ✅ Injects "use client" where needed
- ✅ Sets up proper module resolution
- ✅ Generates TypeScript types

**You get:**
- 0kb JS for server components
- Automatic hydration for client components
- Server-only code never sent to client
- Fast builds and dev experience

---

**Document Version:** 1.0
**Last Updated:** 2025-11-08
**Status:** Technical Reference
**Related Documents:**
- [block-server-render.md](./block-server-render.md) - Block component implementation
- [react-router-idea.md](./react-router-idea.md) - React Router RSC overview
- [RESEARCH.md](../react-router/RESEARCH.md) - React Router RSC implementation analysis

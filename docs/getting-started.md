# Getting Started

## Prerequisites

- Rust 1.80+ (`rustup` recommended)
- ~2GB disk space for V8 (downloaded automatically on first build)

## Build

```bash
cargo build
```

First build takes 5-10 minutes — it downloads and compiles V8. Subsequent builds are fast (~2s).

## Run

```bash
cargo run
```

Starts the server on `http://localhost:3000`.

## Test

```bash
curl http://localhost:3000/       # → <h1>Diamond</h1><p>It works.</p>
curl http://localhost:3000/foo    # → 404
```

## How it works

HTTP requests hit Axum, get dispatched to a pool of worker threads via channels. Each worker creates a fresh V8 isolate from a pre-compiled snapshot, runs the JS handler, and sends the response back. The isolate is disposed after every request — no state leaks between requests.

```
Browser → Axum → channel → Worker Thread → V8 Isolate (from snapshot) → Response → channel → Axum → Browser
```

The JS environment is a blank sandbox. No filesystem, no network, no timers — only the ops we explicitly register (`op_get_request`, `op_send_response`, `op_log`).

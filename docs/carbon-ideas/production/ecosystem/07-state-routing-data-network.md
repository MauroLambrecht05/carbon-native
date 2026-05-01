# State, Routing, Data, Network

## Why this is Tier 1

The framework's reactivity primitives are enough for *intra-component* state. Real apps need: cross-component state, route-driven state, persisted state, server-fetched state, and offline-tolerant state. Solid ships `createStore`; React's ecosystem ships Redux/Zustand/Jotai/etc.; Flutter ships nothing canonical and the community fights about it forever (Provider, Riverpod, Bloc, GetX). **Carbon should ship one canonical answer per concern**, even if it's opinionated and some users disagree.

## State management

**Recommendation: a small `store` primitive layered on signals — not Redux, not MobX.**

```ts
const counter = store({
  count: 0,
  inc() { this.count++ },
  reset() { this.count = 0 },
});

// in a component
text(counter.count);
button({ onTap: counter.inc });
```

Internally each property is a signal; methods are batched; the whole store is serializable for persistence and time-travel. This is roughly Solid's `createStore` + Pinia's ergonomics. Avoid Redux's reducer ceremony; avoid MobX's hidden proxies (they don't compose with the DSL's compile-time analysis).

**Persistence** is a one-liner on top: `persistStore(counter, { key: "counter", storage: kv })`. Storage is pluggable: in-memory, file-backed, SQLite-backed.

**Undo/redo** ships as an opt-in wrapper: `withHistory(counter)` returns the store + `.undo()`/`.redo()`. Time-travel debugger lives in devtools (doc 01) and is the same machinery.

## Routing / navigation

**Recommendation: opinionated file-based router for windows + an imperative API underneath.**

Multi-window is the differentiator vs Tauri (which has it but awkwardly) and vs Flutter (which doesn't really have it on desktop). Carbon's router is window-aware:

```
src/windows/
├─ main/
│   ├─ index.tsx          # /
│   ├─ projects/[id].tsx  # /projects/:id
│   └─ settings.tsx
├─ inspector/             # second window
│   └─ index.tsx
```

Each top-level folder is a window definition; nested files are routes within that window's navigation stack. Deep links (`carbon://projects/123`) and OS URL schemes route into the right window, opening it if needed.

Underneath the file convention is a programmatic API: `router.openWindow("inspector")`, `router.push("/projects/123")`. The file convention is sugar.

## Persistence & data

**Recommendation: bundled SQLite via a first-party `@carbon/sqlite` plugin, plus a file-KV for simple cases.**

SQLite is the right answer for ~90% of desktop apps' persistence needs. Tauri's plugin-sql proves this works. Carbon's plugin wraps `sqlx` (Rust), exposes a typed query API via the DSL, and integrates migrations:

```ts
native fn db = carbon-sqlite.query;
const users = await db<User[]>`SELECT * FROM users WHERE active = ${true}`;
```

Migrations are versioned SQL files in `db/migrations/`; the runtime applies them on app boot, blocking until done.

For simple key-value: `@carbon/kv`, file-backed (one JSON-lines file per namespace), atomic via rename. Don't over-engineer; this is for window positions and recent-files lists.

## Networking

**Recommendation: `fetch`-shaped, capability-gated, with first-class WebSocket and SSE.**

```ts
@needs("net:fetch:api.example.com")
const data = await fetch("https://api.example.com/users");
```

The capability string is the host; wildcards (`*.example.com`) and method scoping (`net:fetch:GET:...`) supported. Permissions enforced in the runtime, not just at build — `@needs` is collected by the build but checked by the runtime sandbox (doc 08).

WebSocket: `socket("wss://...")` returns a `Channel<MessageEvent>` that integrates with the reactivity system. SSE same shape.

gRPC: ship later, as a plugin. Most apps don't need it; those that do can install `@carbon/grpc`.

## Background tasks & scheduling

**Recommendation: three tiers, each with a clear use case.**

1. **`worker fn`** (already in the DSL) — runs on the engine's worker pool, lifetime tied to the app process. For CPU work that should stay off the UI thread.
2. **`@carbon/background`** — long-running tasks that should outlive a single window but die with the app. Cron-like in-app scheduling.
3. **`@carbon/os-tasks`** — OS-level scheduled tasks (Windows Task Scheduler, launchd, systemd-timers). Plugin, gated by `@needs("os:tasks")`. Most apps don't need this.

## Telemetry / observability

**Recommendation: ship hooks, not a vendor; default off.**

```ts
import { trace } from "@carbon/observability";
trace("user-action", { name: "save" });
```

The hook fans out to *user-installed* exporters: an OpenTelemetry exporter (`@carbon/otel`), a Sentry exporter, etc. Carbon itself collects nothing. Structured logs go through the same hook. Always opt-in. Always documented in `@needs("telemetry:emit")`.

## v1 vs later

**v1:** signal-store + persistence, file-based router (single window), SQLite plugin + migrations, KV, fetch + WebSocket, observability hooks.
**Later:** multi-window router conventions, time-travel debugger UI, gRPC plugin, OS-level scheduled tasks, offline-sync abstractions.

## Risks & dependencies

- Bikeshed risk on state mgmt — pick one and defend it. Don't ship "any of these work."
- SQLite migration story is where most apps shoot themselves; document the discipline aggressively.
- Depends on: security (08) for capability enforcement, devtools (01) for time-travel UI.

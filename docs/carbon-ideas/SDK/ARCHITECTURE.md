# Carbon SDK — Architecture

This document is the canonical reference for plugin authors writing native
extensions for Carbon. It describes the contract between a Carbon host and
a plugin: how plugins are loaded, how calls are dispatched, how data
crosses the FFI boundary, how resources and permissions are managed, and
how the system fails safely.

It is paired with focused deep-dives in `docs/`:

- [`docs/01-plugin-abi.md`](docs/01-plugin-abi.md) — exported symbols, v-tables, panic safety.
- [`docs/02-permission-model.md`](docs/02-permission-model.md) — declaration, negotiation, enforcement.
- [`docs/03-ipc-protocol.md`](docs/03-ipc-protocol.md) — wire format, framing, error envelope.
- [`docs/04-lifecycle-and-hot-reload.md`](docs/04-lifecycle-and-hot-reload.md) — load/init/ready/suspend/unload, state preservation.
- [`docs/05-resource-handles.md`](docs/05-resource-handles.md) — opaque IDs, finalizers, leak detection.
- [`docs/06-devtools-integration.md`](docs/06-devtools-integration.md) — counters, timers, log streams, tracing.
- [`docs/07-versioning.md`](docs/07-versioning.md) — ABI versions, semver of `carbon-plugin`.
- [`docs/08-inter-plugin-rpc.md`](docs/08-inter-plugin-rpc.md) — addressing, permissions, deadlock avoidance.
- [`docs/09-threading-model.md`](docs/09-threading-model.md) — runtime injection, cancellation, blocking policy.
- [`docs/10-manifest-schema.md`](docs/10-manifest-schema.md) — the full `plugin.toml` schema.

## 1. Where the SDK sits

```
+--------------------------------------------+
| TS bundle (your app)                       |  Solid components, stores
|   import { invoke, listen } from "@carbon" |
+----------------------+---------------------+
                       |  framed IPC (MessagePack over a binary pipe)
+----------------------v---------------------+
| Carbon host (Rust)                         |  Skia, Taffy, scheduler
|   - IPC router                             |
|   - Plugin loader  ──────►  Plugin .dll    |  THIS SDK targets ──┐
|   - Permission system                      |                     │
|   - Scheduler / scene graph                |                     │
+--------------------------------------------+                     │
                                                                   │
                            +-----------------------+              │
                            |  Native plugin (Rust  | <────────────┘
                            |  or Zig). Loaded via  |
                            |  dlopen. Talks to the |
                            |  host via a v-table.  |
                            +-----------------------+
```

The **engine** is global on the host machine — installed once, not
per-app. Apps are pure TS and ship through the `carbon` CLI. Native
plugins are the *only* code that ships per-app outside of TS.

The SDK is therefore three things:

1. The Rust crate `carbon-plugin` and the Zig module `carbon` — language
   bindings to the host ABI.
2. Templates in `template/{rust,zig}` that scaffold a plugin.
3. Documentation describing the contract well enough that an alternative
   binding (Go, C++, …) could be written without consulting the host
   source.

## 2. Threading & the IPC fabric

Three thread classes matter:

| Thread       | Lives in | Purpose                                           |
|--------------|----------|---------------------------------------------------|
| **UI**       | Host     | Frame loop. Runs scheduler, layout, paint.        |
| **IPC reader** | Host    | Drains the TS pipe; deframes; routes messages.    |
| **Plugin runtime** | Host (per plugin) | Tokio multi-thread pool injected into each plugin. Commands run here. |

The plugin **never** runs on the UI thread. A `command` handler is
either:

- **Synchronous** — the host's IPC reader hops onto the plugin's runtime,
  invokes the function, and posts the reply.
- **Asynchronous** — the handler returns a `Future`; the runtime drives
  it; cancellation is delivered via a `CancellationToken` injected into
  `Call`.

Long-running blocking work (filesystem walks, native syscalls) MUST be
moved to a blocking task (`tokio::task::spawn_blocking` in Rust, an
explicit thread in Zig). The runtime's worker pool is sized for CPU
parallelism, not blocking I/O.

See [`docs/09-threading-model.md`](docs/09-threading-model.md).

## 3. Why this shape (alternatives considered)

### Why a v-table FFI rather than `extern fn`-per-call?

A v-table (one struct of function pointers passed at load) lets the host
add capabilities without breaking older plugins (new fields are
appended; ABI version gates whether a plugin sees them). The alternative
— named symbols looked up via `dlsym` per capability — would force
plugins to know every host symbol at compile time, breaking forward
compatibility. The cost (one indirect call) is irrelevant compared to
serialization.

### Why MessagePack and not JSON / Cap'n Proto / FlatBuffers / a custom binary?

| Candidate     | Pros                                 | Cons                                                 |
|---------------|--------------------------------------|------------------------------------------------------|
| JSON          | Trivial to debug, ubiquitous         | 3–5× larger, allocates strings, no binary blobs      |
| MessagePack   | JSON-shaped, binary, streaming, ext  | Less standard than JSON, slightly more complex       |
| Cap'n Proto   | Zero-copy, schema-checked            | Schema-first — friction for ad-hoc plugin commands   |
| FlatBuffers   | Zero-copy                            | Verbose codegen for what is fundamentally JSON-shaped |
| Custom binary | Smallest, fastest                    | Per-plugin schema burden; we'd reinvent MessagePack  |

We pay a small CPU cost on every call regardless, so MessagePack's mix
of schema-freedom and compact size wins. The TS side gets free debugging
via `msgpack-lite` round-tripping to JSON.

For very large payloads (file contents, image pixels) we sidestep
serialization entirely: the host hands the plugin an `AssetHandle` /
`ResourceHandle`, and the bytes never leave the engine address space.

### Why dlopen-based plugins instead of WASM / subprocess / scripted?

- **Subprocess** would isolate crashes but adds two context switches and
  a syscall per call. Carbon targets 60–144 fps UIs; per-call latency is
  load-bearing.
- **WASM** is attractive for sandboxing but the plugin mission is *to
  call native APIs the engine doesn't ship*. WASM defeats the goal.
- **Scripted** (Lua, JS) duplicates the TS layer.

Native dlopen is the right primitive. We accept the consequence: a
buggy plugin can crash the host. The mitigation is process-level
supervision (`carbon dev` restarts the host on plugin panic) and the
panic-safe ABI described in [01-plugin-abi.md](docs/01-plugin-abi.md).

### Why opt-in hot-reload state preservation?

A plugin that stashes a `RawFd` or a thread-local cannot survive
in-place dll reload. We don't try to be clever: by default reload =
re-init, and authors who want continuity opt in by implementing
`Persist`. See [04-lifecycle-and-hot-reload.md](docs/04-lifecycle-and-hot-reload.md).

## 4. The plugin author's mental model

When you write a Carbon plugin you are writing:

- **State**: a struct held by the host on your behalf. Rebuilt on every
  load (or restored via `Persist`).
- **Commands**: functions called by the TS bundle (or by other plugins).
  Receive typed args, return typed replies, may be async.
- **Events**: pub-sub messages you `emit` and the TS side `listen`s for.
- **Handles**: resources you allocate (file handles, GPU buffers, cursors
  into a database); the host hands TS an opaque ID; finalisation calls
  back into your `Drop`.
- **Permissions**: a declared list in `plugin.toml`. The host gives you a
  `Capabilities` struct at load — `try_take` returns `Some(token)` only
  if the user granted that capability; pass the token into every gated
  host call.

You do **not** write:

- IPC framing — that's the SDK.
- The host runtime — it's injected.
- The serialization format — derive `Serialize`/`Deserialize` (Rust) or
  use a `pub` struct (Zig comptime serializer).

## 5. Project layout

```
SDK/
├─ ARCHITECTURE.md     ← this file
├─ README.md
├─ docs/               ← deep-dives per subsystem
├─ template/
│  ├─ rust/            ← cargo new --lib --carbon-plugin
│  └─ zig/             ← zig init-exe, but cdylib
└─ examples/
   ├─ counter-app/         ← minimal TS app
   └─ system-info-app/     ← exercises plugin + handles + draw + events
```

## 6. Stability commitments

- The **ABI version** in `plugin.toml::runtime.abi_version` is bumped on
  any breaking change to the host ↔ plugin v-table. The host refuses to
  load a plugin whose declared ABI is newer than its own; the plugin's
  `entry` may refuse to initialise if the host is older than its
  required ABI.
- The **plugin SDK semver** (the `carbon-plugin` crate, the Zig
  `carbon-plugin` package) is tracked separately. A patch bump is
  source-compatible; a minor bump may add new opt-in APIs; a major bump
  may break source.
- The **wire format** is versioned in the framing header. Both ends must
  agree; renegotiation is not supported (the host refuses load).

See [`docs/07-versioning.md`](docs/07-versioning.md).

## 7. What's intentionally *not* in scope

- **Cross-plugin shared memory.** If two plugins want zero-copy data
  flow, they must coordinate via a host-issued buffer handle.
  Direct memory sharing is unsound across hot-reload boundaries.
- **GPU access from plugins.** The Skia context belongs to the host.
  Plugins emit scene-graph commands or `draw` records; they do not get a
  raw GPU device.
- **Synchronous IPC from a plugin to the TS bundle.** TS may invoke the
  plugin; the plugin emits events asynchronously. A "command" originated
  by the plugin would deadlock the IPC reader; if you need a request,
  emit an event with a correlation ID and let TS reply with a follow-up
  invoke.

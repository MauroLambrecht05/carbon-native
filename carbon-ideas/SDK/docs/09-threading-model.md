# 09 — Threading Model

Plugins live in a host that is itself multi-threaded. This document
specifies which thread runs what, what's safe to block, and how
cancellation and async are wired.

## 1. The thread inventory

| Thread (or pool)    | Owner   | Purpose                                            |
|---------------------|---------|----------------------------------------------------|
| **UI**              | Host    | Frame loop. Layout, paint, scheduler ticks.        |
| **IPC reader**      | Host    | One per pipe. Deframes, routes, never blocks on user code. |
| **Plugin runtime**  | Host (per plugin) | Tokio multi-thread runtime. All plugin command handlers run here. |
| **Blocking pool**   | Host (shared) | `spawn_blocking` target. Sized to N×CPU cores. |
| **Asset loader**    | Host    | Decodes images, fonts off the UI thread.           |

A plugin only ever runs on **plugin runtime** and **blocking pool**
threads. It does not get a handle to the UI thread; it cannot post
work there directly.

## 2. The runtime is injected

The host owns the tokio runtime and exposes a handle:

```c
void *runtime;                                  // opaque tokio::runtime::Handle
int32_t (*runtime_spawn)(void *runtime, CarbonTask task);
```

The Rust SDK wraps this:

```rust
let handle: tokio::runtime::Handle = cx.runtime();
handle.spawn(async move { /* ... */ });
```

There is exactly one runtime per plugin (not per app), so two
plugins can't starve each other's tasks. Each runtime is configured
from `plugin.toml`:

```toml
[runtime]
worker_threads = 2          # default: max(2, num_cpus / 4)
blocking_pool  = 16         # default: shared with host
```

## 3. Sync vs async commands

```rust
#[command]
fn echo(call: &Call, args: Args) -> Result<Reply> { /* sync */ }

#[command]
async fn fetch(call: &Call, args: Args) -> Result<Reply> { /* async */ }
```

The macro looks at the function signature:

- **Sync** — runs on the runtime as a `spawn_blocking`-equivalent
  worker (tokio's `block_in_place` to avoid two-pool ping-pong).
  Should not block more than ~1ms; see §4.
- **Async** — runs on the runtime's normal worker. May `.await`
  freely. Cancellation is delivered via the `Call::cancel_token()`.

The TS side cannot tell whether a command is sync or async — both look
like `await invoke(...)`. The distinction is purely about how the host
schedules.

## 4. Blocking policy

The plugin runtime is sized for compute parallelism. Blocking on it
starves other commands. Rules:

- **Async I/O**: use it. Tokio is on by default; `reqwest`,
  `tokio::fs`, etc. compose.
- **Sync I/O over a known-fast resource** (e.g. a small `read` on a
  memfd, an in-memory mutex): fine.
- **Sync I/O over an unknown resource** (filesystem, DNS, sockets):
  move to `spawn_blocking`:

```rust
let bytes = tokio::task::spawn_blocking(move || std::fs::read(path)).await??;
```

The SDK exposes a helper:

```rust
let bytes = cx.blocking(move || std::fs::read(&path)).await?;
```

…that wraps `spawn_blocking` and propagates the `Cancelled` reply if
the call is cancelled before the work starts.

## 5. Cancellation

Every `Call` carries a `CancellationToken` (Rust:
`tokio_util::sync::CancellationToken`; Zig: a polled atomic bool).

```rust
#[command]
async fn slow(call: &Call) -> Result<Reply> {
    tokio::select! {
        _ = call.cancelled() => Err(Error::Cancelled),
        out = real_work()    => out,
    }
}
```

The TS side issues `Cancel` (msg kind 0x06); the host flips the token.
Sync commands check `call.is_cancelled()` at loop boundaries. The host
*also* enforces the per-command timeout from `plugin.toml`:

```toml
[commands.fetch]
timeout_ms = 30000     # default; null disables
```

A timeout-killed command receives `Cancelled`; the reply emitted
upstream is `kind: "timeout"`.

## 6. Synchronisation

The plugin's `State` is shared across runtime threads. The SDK
type-checks this — `cx.set_state(state)` requires `State: Send + Sync`.
Use the standard tools:

- `Arc<Mutex<…>>` for mutable data; prefer `parking_lot::Mutex` for the
  shorter critical section.
- `RwLock` if reads dominate writes by 10× or more.
- Lock-free atomic counters (`AtomicU64`) for hot-path increments.
- `dashmap` for sharded maps if you actually measure lock contention.

The SDK does not pick for you. The Rust template uses `AtomicU64` for
the call counter because that's the right tool for that job; it's not
a recommendation to atomic-everything.

## 7. The UI thread is forbidden

A plugin command must never touch host scene-graph state directly.
Effects on the UI happen via:

- Returning data the TS layer renders.
- Emitting events the TS layer subscribes to.
- (Rare, with capability) issuing scene-graph patches that the host
  applies on the next frame.

There is no API to schedule a callback on the UI thread. By design.

## 8. Observability of threading

`carbon dev --thread-trace <plugin>` enables a low-overhead sampler
(based on the host's tracing infrastructure) that records:

- Time spent in each command.
- Time spent on the blocking pool vs the runtime.
- Tasks alive per second.

It surfaces in devtools as a flame chart per plugin.

## 9. What we considered

- **One global tokio runtime shared across plugins.** Rejected — a
  spinning-up plugin can starve another. Per-plugin runtime is more
  memory but the right isolation.
- **Run sync commands on the IPC reader thread.** Rejected — a slow
  sync command would stall every plugin's IPC. Routing back to the
  runtime is a small constant cost.
- **Async-only API (force every command to be async).** Rejected —
  the macro overhead and the .await ceremony for trivial commands like
  `ping` is friction with no benefit.
- **No injected runtime; let plugins ship their own tokio.** Rejected
  — two tokios in one process is a bug factory.

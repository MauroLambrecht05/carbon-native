# 02 — IPC Bridge Anti-Patterns

The IPC bridge is where every WebView runtime eventually bottlenecks. `findings/01-runtime-optimization.md` §2 lays out the cost model. This file lists the design choices that turn IPC from "fine" into "the reason we're rewriting."

---

## 1. JSON for everything

**Bad:** every `invoke` serializes args to JSON, every response parses JSON, even for binary blobs (base64), even for high-frequency events (mouse moves), even for inter-process control messages.

**Cost:** roughly 2 µs per kilobyte each direction on V8 + serde, plus allocator churn. At 1 kHz call rate with 4 KB payloads you are spending 16 ms/sec on serialization alone — a frame budget evaporated.

**Better:**

- **Binary path** for `Vec<u8>` returns — `tauri::ipc::Response::new(bytes)` is the existence proof; we should make it the default for any blob type, not opt-in.
- **Typed channels** (`Channel<T>`) for streaming. Skip `emit`/`listen` for one-to-one streams.
- **Custom URI protocol** (`asset://`, `data://`) for >1 MB payloads — the WebView's network stack handles backpressure and ranges for free.
- **Schema-driven binary** (Cap'n Proto, postcard, MessagePack with extensions) for high-frequency typed messages. Not for app developers to pick — pick one and bake it in.

Concretely: a `#[command]` returning `Vec<u8>` should never be JSON-encoded under the hood. Diagnose and reject this at build time.

---

## 2. Sync-over-async at the boundary

**Bad:** JS calls `await invoke(...)` for what is fundamentally a fire-and-forget event. The microtask queue spins, the JS scheduler stalls, the runtime's scheduler also stalls because it is waiting on a result it doesn't need.

**Better:** two distinct primitives.

- `invoke()` — request/response, has a return.
- `emit()` / channel send — fire-and-forget, no return, no `await`.

The CLI/codegen should refuse to register a `#[command]` that returns `()` as `invoke`-able; force it to `#[event]`. Make the wrong shape unrepresentable.

---

## 3. No backpressure on streams

`Channel<T>` is a great primitive but it has no backpressure by default. A Rust producer that streams 100k items/sec to JS will blow up the renderer's queue, OOM, then crash the WebView.

**Bad:** assume the consumer can keep up. Hope.

**Better:** every channel is bounded. The producer either:
- gets `await`-back-pressured (channel full → `send().await` parks),
- drops (lossy mode, explicit per-channel),
- coalesces (per-frame collapse, e.g. mouse move).

Pick the strategy at channel construction. Default to bounded + park.

---

## 4. Per-event listener registration

Tauri's `emit("foo", ...)` / `listen("foo", ...)` model means every event name has a global listener registry; emitting a "foo" event walks the listener list for every window. With many short-lived components (React unmount/remount), this is a leak vector and an O(N) per emit.

**Bad:** make events global by default, leave it to user code to remember to `unlisten`.

**Better:**
- Channels are scoped to the originating `invoke` and die with it.
- Events are scoped to a window by default; cross-window emit is explicit.
- Component-style libraries can wrap channels in a `useChannel(...)` that auto-cleans.

---

## 5. Reflection-based command dispatch

`#[tauri::command]` macros generate a dispatcher that string-matches on the command name and `serde`-decodes the args. Mistakes in the JS call site fail at runtime with "command not found" / "missing field." This is documented as a top onboarding pain point in the v1 → v2 migration.

**Bad:** keep the runtime dispatch by string and hope the type checker on the JS side catches it.

**Better:**
- Codegen TypeScript declarations from the Rust `#[command]` definitions. `tauri-specta` does this; bake it in, don't make it a third-party plugin.
- The codegen produces named functions, not `invoke('cmd', ...)` strings. Misspellings become TS errors.
- ACL permission identifiers are also codegen'd, so `core:fs:read-text-file` is a constant, not a typo waiting to happen.

The runtime API surface from JS should look like a typed RPC client, not a string table.

---

## 6. Hidden allocations in the hot path

For UI-driving IPC at 60+ Hz, every allocation is paid in jank.

**Bad:** the `invoke` path allocates a fresh `String`, a fresh `Vec<u8>`, a fresh `serde_json::Value`, and a fresh `oneshot::Sender` per call. At 1 kHz that is 4M allocations/sec.

**Better:**
- Pool oneshot channels by size class.
- Pool argument deserializer scratch buffers (thread-local, reset between calls).
- For binary path, use `Bytes` (refcount + slice) instead of cloning.
- Profile with `dhat` or `heaptrack` on a soak test that fires events at 1 kHz for 60 s; allocations should be flat.

---

## 7. The "everything is an event" anti-pattern

It is tempting to model everything — window resize, cursor move, file drop, IPC reply — as the same `Event` enum routed through one bus.

**Bad:** one bus, one big tagged enum, one `match` per consumer. Adding a variant rebuilds every consumer and breaks every plugin.

**Better:** distinct primitives:
- `invoke` — typed request/response.
- `Channel<T>` — typed stream from one producer to one consumer.
- `WindowEvent` — OS-originated, per-window, well-known set.
- App events — domain-specific, inside the app's own crate, not a runtime concern.

Plumbing four narrow types is less work than maintaining one wide type that pretends to be all four.

---

## 8. Panicking inside command handlers

`#[command] fn foo() -> Bar { unwrap() }` is fine until production, when an unwrap panics, the command handler aborts, the IPC waiter on the JS side never resolves, and the UI deadlocks on a spinner.

**Bad:** rely on `panic = "abort"` and call it a day. The frontend has no idea the host died.

**Better:**
- Commands always return `Result<T, AppError>`. The macro enforces it.
- A panic in a command handler is caught (`std::panic::catch_unwind`), reported to the renderer as a typed error, and logged.
- The renderer always gets a response, even if it is `{ error: "panic", trace: "..." }`.

Spinners hanging forever is the worst possible failure mode.

---

## 9. Cross-thread IPC routing without a single owner

Tauri's IPC is conceptually a single mailbox per window, but the runtime allows commands to spawn tasks that emit back from arbitrary threads. Race conditions on window-state-dependent emits show up as "events received in random order on Linux."

**Bad:** any thread can `app.emit_to(window, ...)` and the order on the receiving side is whatever the OS scheduler decides.

**Better:**
- One serializing actor per window; emits are ordered FIFO into it.
- Cross-window broadcasts go through an explicit "broadcast" actor with the same FIFO guarantee.
- Document the ordering guarantee: "events emitted from the same task to the same window are received in order. No other ordering is guaranteed."

---

## 10. Forgetting the JS-side cost

Even with a perfect Rust side, if the JS side does `JSON.parse` on a 5 MB string, the main thread stalls for 50–100 ms.

**Bad:** stream a JSON document through `invoke` and parse it whole.

**Better:**
- For >100 KB JSON: send via `asset://` and let the JS use `await response.json()` (browser-native, can be done off main thread in a Worker).
- For binary: send `ArrayBuffer`, decode with `DataView` lazily.
- For very large datasets that will be queried often: don't ship the whole thing — expose a query command (`get_rows(offset, limit, filter)`).

---

## 11. Treating IPC as the only host ↔ renderer channel

The IPC bridge is for control. The asset protocol, custom URI schemes, and (on some renderers) shared memory are for data. Conflating them puts data weight on a control channel.

**Bad:** ship a 50 MB initial payload as a single `invoke('get_app_state')` response on startup.

**Better:**
- Static assets: bundled, served via `asset://`, decompressed on demand.
- Initial state: split into "render-blocking" (small, embedded in `index.html`) and "post-mount" (fetched via custom protocol, streamed).
- Live state: subscriptions over `Channel<T>`.

Three channels, three purposes. None of them is JSON over `invoke` for a 50 MB blob.

---

## 12. No way to inspect IPC at runtime

When IPC is slow in production, you need to know which command, which payload size, which window, how often.

**Bad:** ship without instrumentation. Tell users to enable debug logs and reproduce.

**Better:** built-in IPC tracer:
- env var `RUNTIME_IPC_TRACE=1` → JSONL log of every invoke (cmd, size, duration).
- DevTools-style overlay (built into the dev build) showing per-command percentiles.
- Counters exposed as a Prometheus endpoint for soak testing.

This is the difference between "users complain it feels slow" and "we know command `fs:read_dir` p99 is 80 ms because users have 10k-file desktops."

---

## Summary

The IPC bridge punishes generality. Pick narrow primitives, type them end-to-end, allocate nothing on the hot path, and never let a payload fall back to JSON-over-strings without an explicit opt-in.

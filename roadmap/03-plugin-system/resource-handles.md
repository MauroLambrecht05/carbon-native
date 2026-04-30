# Resource handles

A plugin owns things that outlive any single command call. A file watcher watches a directory until it's released. A database cursor holds a transaction until it's released. A GPU buffer holds video memory until it's released. A subscription holds a server-sent-events stream open until it's released. The TS code that consumes these things needs a way to refer to them — to send a follow-up command to the same cursor, to listen to events from the same watcher, to release the same buffer — without the bytes of the resource crossing the JS/native boundary.

The shape that solves this is the *resource handle*. The plugin allocates the resource, registers it with the host, gets back an opaque ID, and returns the ID to the TS caller. The TS caller passes the ID back on subsequent calls. The resource itself never leaves the plugin's address space; the host just routes the ID through. When the TS caller is done, it releases the ID and the host calls the plugin's finaliser.

This file is a feature brief. The handle shape is mostly determined: opaque generation:slot u64 with a type tag, wire shape `{ "$h": <u64>, "$t": "<tag>" }`, host-allocated buffers via `host_alloc`/`host_free` with a 16-byte length prefix, TC39 `using` integration for deterministic release, `FinalizationRegistry` fallback for the cases where the developer forgets, leak-counter warnings when handles pile up. The questions are operational: how the wire shape integrates with MessagePack encoders, how `using` lowers in TSX, what the leak-counter thresholds are, what happens to handles across hot reload (already covered briefly in `hot-reload.md`).

## Why opaque IDs and not pointers

The TS layer in carbon-native is in-process to the host (per the architecture in `carbon-ideas/SDK/ARCHITECTURE.md`). In principle, the TS side could hold a `*mut T` directly — the plugin's allocation lives in the same address space as the JS engine. We deliberately don't:

- **Pointers don't cross hot-reload boundaries safely.** When a plugin reloads (per `hot-reload.md`), its address space is replaced. Any pointer the TS side held into the old version of the plugin is now dangling. With opaque IDs, the host invalidates the ID at reload and the TS side gets a clean `kind: "stale_handle"` error on next use.
- **Pointers don't survive a host crash.** The inspector wants to enumerate live handles even if the plugin is in a bad state; a list of pointers we couldn't dereference would be useless. IDs are diff'able, loggable, auditable.
- **Pointers can't be type-checked at the boundary.** A TS caller that passes a `FileWatcher` ID where a `DbCursor` is expected should fail at the host before reaching the plugin — there's no language-level type system across the JS/native boundary, but type tags in the ID give us cheap runtime checking.
- **Pointers leak provenance.** Knowing that the file watcher lives at `0x7f3a08c01200` tells you something about the host's heap layout; opaque IDs are uniform 64-bit values that reveal nothing.

The cost of using opaque IDs is one indirection: a per-plugin `HashMap<HandleId, Box<dyn Any>>` (or equivalent) on the host side. The lookup is one hash, a couple of cache lines of memory access. Not measurable on any plugin we can imagine.

## The wire shape

Every handle on the wire is a tagged object:

```msgpack
{ "$h": <u64>, "$t": "<type-tag>" }
```

The `$h` is the host-allocated u64 ID. The `$t` is a short string the plugin chose at registration (`"FileWatcher"`, `"DbCursor"`, `"GpuBuffer"`). Both keys use `$`-prefix to make handle objects visually distinct from regular MessagePack maps in logs and in the inspector.

The encoding choice — JSON-shaped tagged map rather than a custom MessagePack extension type — has a few benefits:

- It's debuggable. A handle visible in the IPC log reads as `{ "$h": 1234567890, "$t": "FileWatcher" }`; a custom MessagePack extension type would be opaque bytes.
- It survives translation. If the value gets pretty-printed to JSON in the inspector, the handle still looks like a handle. If the wire ever needs to flow through a non-MessagePack channel (a debugging tool that dumps to JSON, say), the handle shape is preserved.
- It's parsable on either side without coordinating extension-type registries.

The cost is two bytes more per handle than a MessagePack extension type would be (the keys `"$h"` and `"$t"` plus the map framing). Not worth optimising; handles are not high-frequency on the wire.

## The 64-bit ID layout

The u64 ID is structured, not a flat counter. The layout, lifted from `carbon-ideas/SDK/docs/05-resource-handles.md`:

```
 63                                    16 15           0
 +-------------------------------------+--+--------------+
 |             plugin id (16 bits)     |  |  handle nonce|
 +-------------------------------------+--+--------------+
                                       ▲
                                       │
                                      16-bit type-tag index
                                      (resolved against per-plugin table)
```

- **Top 16 bits: plugin id.** Assigned by the host at plugin load (a counter incremented per `carbon_plugin_entry` call). Unique within a host instance. Means a handle issued by plugin A can be statically identified as not-from-plugin-B before any dispatch happens — if a TS caller mistakenly routes a `FileWatcher` from plugin A to a command on plugin B, the host rejects with `kind: "bad_handle", data: { reason: "wrong_plugin" }` instantly.
- **Middle 16 bits: type-tag index.** Per-plugin, indexes into a small table the plugin registered with the host (e.g. plugin A's table has `0 → "FileWatcher", 1 → "DbCursor"`). The string `$t` in the wire shape is a redundant label for human inspection; the actual fast-path check uses this index. A wrong-type cast from TS (passing a `DbCursor` where a `FileWatcher` is expected) is caught at the host before the plugin sees it, in roughly 20 ns.
- **Bottom 32 bits: monotonic nonce.** Allocated per-plugin per-handle, never reused within the plugin's lifetime. This is the generation:slot identity in a packed form — a slot is implicit (the host's hashmap key is the whole 64-bit value, so collisions are impossible by construction); the nonce is what makes use-after-free detectable.

The implication for plugin authors: handle IDs are not "just an integer." A plugin that synthesises a u64 and tries to pass it as a handle gets rejected (the plugin id field doesn't match its own assigned id). This is intentional; handles must be host-allocated.

The 16-bit plugin-id field caps simultaneous loaded plugins at 65k per host. This is more than enough for any realistic app (the four reference plugins plus typical user plugins is a dozen at most); the plugin id is reused if and only if a plugin is fully unloaded, in which case any TS code holding stale handles gets `bad_handle` errors regardless.

## Registering a handle from the plugin side

The Rust SDK API, lifted from the source doc:

```rust
use carbon_plugin::{Handle, HandleVTable, Call};

pub struct Watcher { /* notify-rs handle, channel, ... */ }

impl Drop for Watcher {
    fn drop(&mut self) { /* close fds */ }
}

#[command]
async fn watch_dir(call: &Call, args: WatchArgs) -> Result<Handle<Watcher>> {
    let token = call.capabilities().fs_read.clone()
        .ok_or(Error::PermissionDenied("fs.read"))?;
    let w = Watcher::start(&args.path, &token)?;
    Ok(call.register_handle(w, "FileWatcher"))
}
```

Internally, `register_handle` calls the host's v-table `handle_register(vtable, Box::into_raw(Box::new(w)))` — the plugin allocates a `Box<Watcher>`, leaks it (the host is now responsible for freeing), and gets back the u64 ID. The `vtable` argument is generated once per `T` via a const item:

```c
typedef struct CarbonHandleVTable {
    const char *type_tag;       // matches $t on the wire
    void (*free)(void *obj);    // host calls on release
    int32_t (*describe)(void *obj, CarbonByteBuf *out); // optional, for devtools
} CarbonHandleVTable;
```

The `free` callback invokes Rust's `Box::from_raw(obj as *mut Watcher); drop(_)` — `Drop` runs synchronously on the runtime thread the host chooses for finalisation, with the handle's storage reclaimed by the host's hashmap. The `describe` callback is optional and renders a one-line summary for the inspector ("FileWatcher: /var/log, 3 events buffered"). It must be cheap and side-effect-free; the inspector calls it on every refresh.

Tier-2 languages (C/C++ via the documented C ABI) do this manually. The SDK ships a `<carbon_handle.h>` header with the v-table struct and helper macros; plugin authors fill in the v-table themselves and call `host->handle_register` directly. The Zig SDK (when it lands at v1.1) emits the v-table via comptime reflection over the registered types, same as Rust's macro emits via proc-macro reflection.

## `host_alloc` and `host_free`: the cross-boundary buffer story

Some commands return *bytes* rather than handles — a serialised structure, a chunk of decoded image data, an event payload. Those bytes have to travel from the plugin's memory to the host's MessagePack encoder, eventually to the JS engine. The complication is that the plugin and host may use different allocators (the plugin's Rust default, mimalloc in the host, or anything else) — so the plugin can't just give the host a pointer to its own malloc'd memory and let the host free it later.

The pattern, lifted from the SDK doc and adapted: the plugin allocates buffers via `host->host_alloc(size)`, fills them, returns the pointer back through the v-table. The host's encoder reads the bytes and calls `host->host_free(ptr)` when done. Both the alloc and the free go through the host's allocator; the plugin doesn't need to know which one it is.

To make ownership transfer unambiguous, every host-allocated buffer carries a 16-byte length prefix:

```
+----------------+----------------+--------------------+
| length (8B)    | flags (8B)     | data (length bytes)|
+----------------+----------------+--------------------+
                                  ▲
                                  │
                                 returned pointer points here
```

The returned pointer is to the `data` start; the length and flags are at `ptr - 16`. The host's `host_free` reads the prefix to know how much memory to free without the plugin having to track it. The flags byte (only the low bit used initially) marks whether the buffer is the host's responsibility to free or whether the plugin retained ownership; this matters for fast-path zero-copy cases where the plugin returns a buffer it intends to reuse.

The length prefix is not part of the buffer's contents that the consumer sees; it's bookkeeping for the host. The consumer (the MessagePack encoder, the inspector, etc.) sees a `(ptr, length)` pair derived from the prefix.

This pattern matches what `napi-rs`, Node's N-API external buffers, and Wasm component model's resource types all do. It's well-trodden ground; the only Carbon-specific bits are the 16-byte prefix layout and the free-ownership-flag semantics.

## TC39 `using` integration

The TS-side ergonomics are built on TC39's stage-3 explicit-resource-management proposal — the `using` keyword and `Symbol.dispose`. A handle returned from `invoke` is wrapped in a `Disposable` class whose `[Symbol.dispose]` calls the host's release path:

```ts
{
  using w = await invoke<Handle<"FileWatcher">>("sysinfo::watch_dir", { path: "/var/log" });
  for await (const ev of w.events()) { ... }
}  // dispose runs on scope exit; host calls vtable.free synchronously
```

`using` lowers in modern TS (and in carbon-native's TS pipeline via Babel + Bun) to a try/finally block that calls `w[Symbol.dispose]()` at the end of the scope, regardless of whether the scope exits normally or via exception. This is the deterministic, syntactic, opt-in shape we want: the developer types `using`, and resources are released exactly when the lexical scope ends.

The handle's `Disposable` class also implements `Symbol.asyncDispose` for `await using` — needed when the release itself does async work (e.g. closing a TCP connection that has to be flushed). For most handles, sync `dispose` is enough.

The carbon-native runtime injects the `Handle` class as a runtime-provided global (or via an SDK-provided import); the plugin's TS bindings use it transparently. The wire-decoding step in the runtime turns the `{ "$h": ..., "$t": ... }` map into a `Handle` instance with the right type tag.

## `FinalizationRegistry` fallback and leak counters

`using` is opt-in. A developer who forgets to type `using` — or whose handle escapes its declaring scope intentionally and gets stored in a long-lived data structure — has a handle that doesn't get released by the deterministic path. We don't want those handles to leak forever.

The fallback is JavaScript's `FinalizationRegistry`. When the runtime constructs a `Handle` instance, it registers it with a per-app `FinalizationRegistry`; the registry's callback runs (eventually, at the engine's discretion) when the JS object is garbage-collected. The callback calls the host's release path with the handle ID.

The catch is that `FinalizationRegistry` callbacks are unreliable. V8 may run the callback promptly; it may delay it; it may never run it (if the engine shuts down before the next GC, the handle leaks until process exit). The proposal explicitly says callbacks "may not be called at all." This is a real limitation, not a paranoid worry.

The mitigation is the **leak counter and warning system**. The host tracks per-plugin live handle counts. When the count exceeds a threshold, the inspector prints a warning:

```
sysinfo (PID 12345)
├─ FileWatcher        ×3   (oldest 4m12s)
├─ DbCursor           ×1   (oldest 12s)
└─ ProcessHandle      ×0
```

Per-plugin caps come from `plugin.toml`:

```toml
[handles]
max_live = 256
warn_at  = 192
```

Exceeding `warn_at` emits a one-line devtools warning, with the offending handle's stack trace at allocation if available (debug builds only; release strips the stack capture). Exceeding `max_live` makes `register_handle` return `Error::TooManyHandles` instead of allocating — a back-pressure mechanism that prevents a runaway leak from exhausting host memory.

The thresholds are per-plugin and per-handle-type so a plugin with one type that legitimately has thousands (a server plugin tracking client connections) doesn't drown out warnings about a different type that's leaking.

The leak counters are also surfaced to the developer's terminal in dev mode — `carbon dev --watch-handles` enables periodic snapshots ("FileWatcher count: 3, no change in 60s"). This is the dev-loop integration; the same data drives the inspector panel and the production telemetry (when the telemetry plugin is loaded).

## Hot reload semantics for handles

Handles are scoped to a plugin instance. When the plugin reloads (`hot-reload.md`), all live handles release synchronously — the host iterates and calls each handle's `vtable.free` before `dlclose`. Any TS code holding a handle gets `kind: "stale_handle"` on its next operation against that handle.

This is intentional. A v1 file watcher and a v2 file watcher (after reload) are not the same object even if their fields match. The plugin author who wants continuity across reload has two options:

- **Implement `Persist`** (per `hot-reload.md` phase 2). The plugin serialises its handle state on `persist_save`, deserialises on `persist_load`, and reissues equivalent handles with new IDs in `on_ready`. The TS layer sees the old handles go stale and either retries (the recommended pattern) or surfaces the staleness to the user.
- **Surface a "re-acquire" command.** A handle that becomes stale calls back into the plugin to acquire a fresh equivalent handle ("watch this same directory again"). The TS-side error handler retries on `stale_handle` automatically if the SDK's helper wraps it.

Either way, the host doesn't try to bridge handles across plugin instances. The discipline is "reload invalidates; the TS layer reacquires." Cleaner than trying to silently transparently rebind across an invisible boundary.

## What about handles passed between plugins?

Inter-plugin RPC (per `inter-plugin-rpc.md`, which is itself a CHOICE about whether we even ship that at v1) involves one plugin invoking another. If the response includes a handle, that handle's ID is opaque to the calling plugin — the calling plugin doesn't dispatch against it directly, it passes it back to the issuing plugin via further RPC.

The plugin-id field in the ID layout is what makes this safe. Plugin A holds a handle issued by plugin B; A passes it to a command on B; B's handle table has the matching entry; the lookup succeeds. If A passed the same handle to a command on plugin C, C's handle table doesn't have it (the plugin-id doesn't match), and the host rejects with `bad_handle` before C sees the call.

This is the ground truth for cross-plugin handle sharing: handles are addressable across plugins (they have a unique 64-bit ID), but only the issuing plugin can actually use them. Other plugins can pass them around — like an opaque token — but can't dereference.

## Cost model

Per-handle overhead at allocation:
- One MessagePack-encode step on the wire (the `{ "$h": ..., "$t": ... }` map): ~50 ns.
- One hashmap insert in the host's per-plugin handle table: ~100 ns.
- One `Box::into_raw` in the plugin: ~10 ns.
- Total: ~150 ns per `register_handle` call.

Per-handle overhead at use (every command call that includes a handle in args):
- One MessagePack-decode of the map: ~30 ns.
- One plugin-id check: ~5 ns.
- One type-tag check: ~5 ns.
- One hashmap lookup: ~50 ns.
- Total: ~100 ns per handle-using call.

Per-handle overhead at release:
- One `Symbol.dispose` invocation in JS: ~50 ns (engine-dependent).
- One IPC roundtrip to the host: ~few microseconds (this is the dominant cost).
- One `vtable.free` call into the plugin: ~10 ns plus whatever `Drop` does.
- Total: dominated by the IPC roundtrip; on the order of single-digit microseconds.

These costs are well below any realistic threshold. A plugin issuing thousands of handles per second pays a few hundred microseconds of overhead per second. Lost in the noise.

The memory cost of the host's per-plugin handle table is roughly 64 bytes per live handle (the hashmap entry plus the boxed plugin-side object's size). A plugin with 1000 live handles uses ~64 KB on the host side. Bounded by the `max_live` cap.

## Why this is a v1 commitment

The handle pattern is the foundation for the future tiered-sandboxing story (`sandboxing-tiers.md`). When subprocess plugins land at v1.5, the same handle ID format works across the process boundary — the host serialises the ID through the shared-memory ring, the subprocess sees the same opaque token, the host's broker validates that the calling plugin's ID matches before forwarding the call. No ABI change is needed for tier-2 plugins to use handles.

The handle pattern is also what makes hot reload safe (per `hot-reload.md`) — the deterministic invalidation across reload couldn't work if pointers were the underlying mechanism. Handles enable the entire dev-loop story.

These two cross-cutting benefits are why handles ship in v1 even though the four reference plugins barely use them today (`carbon-clipboard`, `carbon-image`, `carbon-fast-math` are mostly stateless command-response; only `carbon-audio` has long-lived state). We're paying the design cost early so the v1.5 and v2 stories are unblocked.

## Open sub-questions

1. **What's the precise definition of "describe must be cheap and side-effect free"?** A plugin that does a 100 ms blocking call in `describe` would tank the inspector's refresh rate. We probably want a hard timeout (50 ms?) with the host logging a warning if exceeded. Decide whether to enforce.
2. **How does `host_alloc` interact with the chosen global allocator** (`02-binary-size-and-cold-start/allocator-choice.md`'s mimalloc decision)? The buffers cross the JS/native boundary, and mimalloc's per-thread arenas mean a buffer allocated on one thread and freed on another goes through a slower path. Probably fine; worth measuring.
3. **What's the policy when a plugin returns a buffer it doesn't own** (the flags-byte's "plugin retained ownership" mode)? This is for zero-copy fast paths where the plugin has a long-lived buffer and just hands the host a slice. The lifetime story is delicate — the plugin must not free the underlying buffer while the host's encoder is still reading it. Probably gate this behind a per-call lock; don't ship the fast path until the four reference plugins demonstrate they need it.
4. **Should handle IDs be guessable?** A monotonic nonce is guessable; an attacker who knows that plugin A issued IDs 1, 2, 3 can guess that 4 is next. For our threat model (in-process trusted plugins) this doesn't matter. For tier-2 cross-process, an attacker who can observe one ID could in principle forge another — though the plugin-id+type-tag check still rejects the forge unless the attacker also knows the registered tags. Worth considering whether to use random nonces for tier 2 specifically.
5. **What's the inspector's UX for the `describe` output?** A tree view with the description inline? A separate "details" panel that calls `describe` on focus? Decide once the inspector front-end is in design.

# 05 — Resource Handles

A handle is the SDK's mechanism for letting TS code refer to a thing
that lives in the plugin: a file watcher, an open database cursor, a
subscription, a GPU buffer. The bytes never cross IPC; the TS side gets
an opaque `u64` ID that it passes back to issue further commands or
release the resource.

## 1. The wire shape

A handle on the wire is:

```msgpack
{ "$h": <u64>, "$t": "<type-tag>" }
```

The `$h` is the host-allocated ID; `$t` is a short string the plugin
chose at registration. The TS-side runtime wraps these into a `Handle`
class with a `[Symbol.dispose]` method so that `using` (TC39 explicit
resource management) works:

```ts
{
  using w = await invoke<Handle<"FileWatcher">>("sysinfo::watch_dir", { path: "/var/log" });
  for await (const ev of w.events()) { ... }
}  // dispose runs HandleRelease
```

## 2. The plugin side

You allocate the resource, you register it, you get an ID:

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

`Handle<T>` is `Serialize` and emits the wire shape above. Internally
the SDK calls `host->handle_register(vtable, Box::into_raw(Box::new(w)))`;
the v-table is generated once per `T` and uses `Box::from_raw` +
`drop` for finalisation.

## 3. The vtable for finalisation

```c
typedef struct CarbonHandleVTable {
    const char *type_tag;       // matches $t on the wire
    void (*free)(void *obj);    // host calls on release
    int32_t (*describe)(void *obj, CarbonByteBuf *out); // optional, for devtools
} CarbonHandleVTable;
```

`describe` is optional and runs synchronously to render a one-line
summary in the handles devtools panel ("FileWatcher: /var/log, 3
events buffered"). It must be cheap and side-effect free.

## 4. ID encoding

```
 63                                    16 15           0
 +-------------------------------------+--+--------------+
 |             plugin id (16 bits)     |  |  handle nonce|
 +-------------------------------------+--+--------------+
                                       ▲
                                       │
                                      16-bit type tag index
                                      (resolved against per-plugin table)
```

- Top 16 bits identify the plugin (assigned at load).
- Middle 16 bits index the type tag table (so a wrong-type cast on the
  TS side is detectable cheaply at the host before the plugin sees it).
- Bottom 32 bits are a monotonic nonce.

A handle issued by plugin A *cannot* be passed to plugin B's commands
— the host rejects with `kind: "bad_handle", data: { reason: "wrong_plugin" }`.

## 5. Release timing

The TS side **must** release. The runtime tries hard:

- A `Handle` returned from `invoke` is wrapped in a Disposable; if used
  in a `using` block, dispose runs on scope exit.
- If the user forgets, a `FinalizationRegistry` releases on GC. This is
  unreliable (V8 may never run it) and emits a *leak* warning to
  devtools the first time a per-plugin counter exceeds the configured
  threshold.

On the plugin side, `Handle::drop` runs synchronously when the host
calls `vtable.free`. If your `Drop` blocks (closes a TCP connection
that takes 5s), it blocks the IPC reader. Move blocking teardown to
`spawn_blocking`:

```rust
impl Drop for Watcher {
    fn drop(&mut self) {
        let inner = std::mem::take(&mut self.inner);
        carbon_plugin::runtime().spawn_blocking(move || {
            drop(inner); // synchronous, slow
        });
    }
}
```

## 6. Leak detection

The host tracks per-plugin live handle counts. `carbon dev --watch-handles`
prints a tree:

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

Exceeding `warn_at` emits a devtools warning; exceeding `max_live`
makes `register_handle` return `Error::TooManyHandles` instead of
allocating.

## 7. Hot reload

Handles are scoped to the plugin instance. On reload they all release
(the host iterates and calls `vtable.free` before dlclose). Any TS code
holding the handle gets `kind: "stale_handle"` on the next op.

This is the right default — a v1 file watcher and a v2 file watcher
are *not* the same object even if the field shapes match. If you need
continuity, surface a *re-acquire* command and have TS retry on
`stale_handle`.

## 8. Why opaque IDs and not raw pointers?

We considered passing pointers directly across IPC (the TS layer is
in-process to the host, so it could in principle hold a `*mut T`):

- Pointers don't cross hot-reload boundaries safely.
- Pointers don't survive a host crash (devtools wants to enumerate
  handles even if the plugin is down).
- Pointers can't be diff'd, logged, or audited.
- Type tags in the ID let us reject mis-routed handles at the host
  before the plugin sees them.

The cost is one indirection (a per-plugin `HashMap<HandleId, Box<dyn
Any>>`). Negligible.

## 9. Alternatives for the TS API

We considered three TS shapes:

| Shape                               | Verdict                                          |
|-------------------------------------|--------------------------------------------------|
| Plain object with a `release()` method | Forgettable, no compiler help                |
| `WeakRef` + finalisation only       | Unreliable; we lose deterministic close          |
| `using` (TC39 explicit dispose) ✓   | Deterministic, syntactic, opt-in                 |

The DSL `using` keyword in TSX lowers to TC39 dispose. The combination
is the same shape JavaScript programmers already know from Symbol-based
async iterators — it should feel native.

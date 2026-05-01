# 04 — Lifecycle and Hot Reload

A plugin's life on the host is a finite-state machine. This document
specifies the states, the transitions, and how state crosses a
hot-reload boundary.

## 1. The state machine

```
        ┌────────────┐
        │  Unloaded  │   ◄────────────────┐
        └─────┬──────┘                    │
              │ host calls dlopen+entry   │
              ▼                           │
        ┌────────────┐                    │
        │  Loading   │   abi/perm checks  │
        └─────┬──────┘                    │
              │ entry returned 0          │
              ▼                           │
        ┌────────────┐                    │
        │   Ready    │ ─── on_suspend ──► │
        └─────┬──────┘                    │
              │  hot reload triggered     │
              ▼                           │
        ┌────────────┐ persist_save       │
        │ Reloading  │ ──► (bytes stash)  │
        └─────┬──────┘                    │
              │ dlclose, dlopen new dll   │
              ▼  persist_load(bytes)      │
        ┌────────────┐                    │
        │   Ready'   │ ───── on_unload ───┘
        └────────────┘
```

The transitions emitted to devtools as `<plugin>::lifecycle` events:

- `loading`, `ready`, `suspended`, `resumed`, `reloading`,
  `reloaded`, `unloading`, `unloaded`.

## 2. Callback contract

| Hook             | When                                  | Allowed to fail? | If it fails           |
|------------------|---------------------------------------|------------------|-----------------------|
| `entry`          | Once per dlopen                       | Yes              | Plugin not loaded     |
| `on_ready`       | After successful entry, before first command | Yes      | Treated as init failure; plugin unloaded |
| `on_suspend`     | App backgrounded / system sleep      | No (best effort) | Logged                |
| `on_resume`      | App foregrounded / wake             | No                | Logged                |
| `persist_save`   | Before unload during hot reload      | Yes              | Reload falls back to fresh init |
| `persist_load`   | After entry of the new dll           | Yes              | Logged; plugin starts fresh |
| `on_unload`      | Final teardown                        | No                | —                     |

`on_unload` runs on the runtime, *not* the IPC reader. Block freely;
the host has already stopped routing calls.

## 3. Hot reload — the default

Hot reload re-runs the full path: file change → `on_unload` → dlclose →
dlopen → entry → `on_ready`. State is dropped. This is fine for plugins
whose state is reconstructible (the counter; a connection pool that
auto-reconnects).

```toml
# plugin.toml
[runtime]
hot_reload = true     # the default during dev
```

The host watches the artifact (`target/release/<plugin>.dll`) for an
mtime change. To prevent thrash, reloads are debounced 250ms.

## 4. Hot reload — with persistence

If your plugin holds a long-running TCP connection, an in-memory cache
that takes minutes to warm, or any state expensive to recreate,
implement `Persist`:

```rust
use carbon_plugin::{Persist, persist};

#[persist]
impl Persist for State {
    fn save(&self) -> Result<Vec<u8>, PersistError> {
        bincode::serialize(self).map_err(Into::into)
    }
    fn load(bytes: &[u8]) -> Result<Self, PersistError> {
        bincode::deserialize(bytes).map_err(Into::into)
    }
}
```

The host:

1. Calls `persist_save` on the old plugin; stashes the bytes in
   process memory keyed by `(plugin_name, abi_version)`.
2. Drops the old library.
3. Loads the new one.
4. Calls `persist_load` with the stashed bytes.

Bytes are **not** persisted across host restarts. If you need that, use
the regular fs API.

### Schema evolution

The on-disk shape of `State` changes between dev iterations. The
`Persist` derive emits a magic prefix; a mismatched magic causes
`persist_load` to return `PersistError::SchemaMismatch`, the host falls
back to fresh init, and devtools shows a one-line warning. This is the
right default — wrong-shape state crashing the plugin would be worse.

If you need explicit migration (production, paid customers), use:

```rust
fn load(bytes: &[u8]) -> Result<Self, PersistError> {
    State::migrate_v1_to_v2(bytes).or_else(|_| State::load_v2(bytes))
}
```

## 5. What survives reload regardless

- **HandleId allocations** are scoped to the plugin instance; on reload
  they are invalidated and the host issues `kind: "stale_handle"` to
  any TS code still holding one. This is *intentional* — a handle into
  v1 of the plugin should not be honoured by v2.
- **Subscriptions** persist across reload from the TS side's view; the
  host re-emits no replay events automatically (the new plugin must
  explicitly emit if it wants a startup signal).
- **Pending invokes** are cancelled with `kind: "cancelled", data:
  { reason: "reload" }` — the TS layer typically retries.

## 6. Suspend/resume vs. unload

A plugin may be `suspend`ed without being unloaded — the OS suggests the
app is backgrounded, or the user navigated away from a view that is the
plugin's only consumer. During suspend:

- Commands continue to route. A long-running async command should
  observe `cancel_token.is_suspended()` and back off.
- Events buffer (per the channel's policy, see §6 of
  [03-ipc-protocol.md](03-ipc-protocol.md)).
- Background tasks (`runtime.spawn`) are *not* paused — that's the
  plugin's responsibility. The host sends a single `on_suspend`
  callback; the plugin reacts.

Resume reverses everything.

## 7. Order of teardown on unload

Order matters because handles can hold OS resources:

1. `on_suspend` (if not already suspended).
2. Cancel all in-flight commands; wait up to `command_queue_depth × 50ms`
   for them to drain.
3. Drop all live `HandleId`s — the host iterates and calls
   `handle_release` for each.
4. `on_unload` — last chance to flush.
5. `dlclose`.

If step 3 takes >500ms total, the host logs a leak warning and proceeds
anyway. Production plugins should never reach that path.

## 8. Failure recovery

A panic from any callback is caught at the FFI boundary (see
[01-plugin-abi.md §5](01-plugin-abi.md)). The current command's reply
is `kind: "internal"`. The plugin is *not* automatically unloaded —
panicking in one command should not take down the whole plugin. After
3 panics in 60s, the host marks the plugin `quarantined` and refuses
further commands until reload.

A panic from `entry` or `on_ready` *does* unload the plugin; load
considered failed.

## 9. Alternatives considered

- **Versioned dlopen with both libraries live** (load v2 alongside v1,
  drain v1, then close). Considered; rejected for v1 because two live
  copies double process memory and risk symbol collisions on Linux.
  Worth revisiting if reload-induced jank becomes a complaint.
- **Save state to disk between reloads** to survive host restart.
  Easy to add in `Persist` (the bytes are already there); we just don't
  do it by default because most plugins don't want crash recovery.
- **Erlang-style supervision tree** (if a plugin crashes, restart with
  exponential backoff). The current "3 panics → quarantine" rule is a
  light version of this; full supervision feels like overengineering
  given how few plugins a typical app has.

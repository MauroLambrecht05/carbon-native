# Hot reload during development

Hot reload is the dev-loop feature that turns "change a line in a Rust plugin" into "see the change in the running app within 500 ms, without restarting the host or losing the app's other state." It's the single feature that decides whether plugin authoring feels Flutter-class or feels like writing a 1990s Apache module. If a plugin author has to kill the host, restart, navigate back to wherever they were testing, and reproduce the bug every time they save, plugin authoring is a chore. If saving the file means seeing the change in the next frame, plugin authoring is fun.

This is a feature brief, not a CHOICE file. The shape is mostly determined: drop-state by default, opt-in `Persist` for plugins that need to keep long-lived resources warm, debounced file-watch on the build artefact, dlclose+dlopen on the host side, devtools event for every transition. The questions in this document are the operational ones — Windows file-locking, panic-quarantine policy, what gets disabled in production builds, how the lifecycle maps onto the v-table, and a handful of edge cases around handles and subscriptions.

## What hot reload actually means here

The shape we're building, lifted from `carbon-ideas/SDK/docs/04-lifecycle-and-hot-reload.md`:

1. The plugin author runs `cargo build --release` in the plugin's folder. The build produces a new `target/release/<plugin>.dll` (or `.so`/`.dylib`).
2. The kernel's plugin-watcher notices the artefact's mtime changed.
3. After a 250 ms debounce (avoid thrash on the linker's "write the file twice" pattern), the kernel begins the reload sequence.
4. The kernel calls `persist_save` on the old plugin (if it implements `Persist`); stashes the bytes in process memory keyed by `(plugin_name, abi_version)`.
5. The kernel calls `on_unload` on the old plugin; releases all live handles; closes the old `.dll`.
6. The kernel opens the new `.dll`; calls `carbon_plugin_entry`; calls `persist_load` with the stashed bytes (if `Persist` is implemented and the schema magic matches); calls `on_ready`.
7. The kernel emits a `<plugin>::lifecycle reloaded` event; the inspector shows it; the user's `using` blocks holding stale handles get `kind: "stale_handle"` on their next op and either retry or surface to the user.

Total wall-clock budget: under 500 ms from save-to-visible-change for a reasonable plugin. The Rust compile dominates (cargo's incremental compile is typically 200–600 ms for a tiny plugin); the actual host-side reload is supposed to be under 50 ms.

This shape is the v1 commitment. Two phases of polish:

- **Phase 1 (v1.0):** drop-state hot reload always works. `persist_save`/`persist_load` are stubs; every reload starts from a fresh init. The plugin author sees their code change but loses any in-memory state. For most plugins this is fine — the four reference plugins (clipboard, image, audio, fast-math) have no state worth keeping; reloading from scratch is invisible.
- **Phase 2 (v1.1+):** `Persist` trait fully wired. Plugins that hold a long-running TCP connection, an in-memory cache that takes minutes to warm, or any state expensive to recreate, opt in via a derive macro and survive reloads with state intact.

The v1.0/v1.1 split exists because `Persist` has hidden costs (schema-evolution policy, what counts as a compatible change, the stash's keyed-by-(name, abi_version) semantics) and we'd rather ship the simple thing first, exercise it against the four reference plugins, and add the persistence layer once the simple shape is in production.

## The Windows file-lock problem

This is the load-bearing operational issue. On Linux and macOS, when the host calls `dlopen` on a `.so`/`.dylib`, the OS keeps the file's data in memory but doesn't keep the file handle open in a way that prevents other processes from rewriting the file. The plugin author can `cargo build --release` while the host is running, and the build's `mv target/release/.foo.dll.tmp target/release/foo.dll` rename succeeds.

Windows is different. `LoadLibraryW` (and `LoadLibraryExW`, the hardened variant we use per `loader-hardening.md`) holds a real file lock on the `.dll` for the duration that it's loaded. The plugin author runs `cargo build --release`; cargo's link step tries to write `target/release/foo.dll`; Windows refuses with `ERROR_SHARING_VIOLATION` (32). The build fails. The plugin author is confused, kills the host, rebuilds, restarts the host, has lost all their state.

The standard workaround is **copy-to-temp loader.** The kernel never `LoadLibraryExW`s the build artefact directly. Instead, on every plugin load:

1. Compute a content hash (BLAKE3 of the file bytes, 16 bytes is plenty).
2. Copy `target/release/foo.dll` to `${TEMP}/carbon-plugins/<plugin-name>-<hash>.dll`.
3. `LoadLibraryExW` the copy.

Now Windows holds the lock on the temp copy, not on the build output. The plugin author's next `cargo build --release` writes a new `target/release/foo.dll` freely; the kernel's watcher notices, copies again to a different temp filename (different content hash), loads the new copy, unloads the old copy, deletes the now-unused temp file.

The bookkeeping has a few details:

- The temp directory accumulates files if the host crashes between load and unload. On startup, the host enumerates `${TEMP}/carbon-plugins/` and deletes anything not currently loaded. Belt-and-braces: on shutdown (clean or via `atexit`-style hook), do the same.
- Two hosts running on the same machine (two `carbon dev` sessions in two project folders) will each maintain their own temp copies. The hash-suffixed filenames prevent collisions even if two plugins have the same name.
- The copy itself takes a couple of milliseconds for typical plugin sizes (200 KB clipboard, 1–2 MB image-decoder). Lost in the noise of the rest of the reload sequence.
- macOS and Linux skip the copy. The watcher detects mtime change, the kernel `dlclose`s the old handle, `dlopen`s the build output directly. No temp file. We use the same code path under the hood — the platform-specific bit is "should we copy first?" — but the operational expense is paid only on Windows.

This pattern is borrowed from how Visual Studio's edit-and-continue and how `cargo-watch`-based dev loops work for native servers. It's well-trodden ground; the failure modes (temp-dir permission issues, antivirus interference scanning every copy) are known and mostly cosmetic.

## The dlclose-then-dlopen ordering problem

On Linux there's a subtler issue: `dlopen` is reference-counted. If anyone in the process held a function pointer obtained from the old `.so`, the OS won't actually unmap the old library until the last reference is dropped. The new `dlopen` of the same path then hits the still-mapped old library and you get either two copies or address conflicts depending on the platform's exact behaviour.

The fix is the discipline already imposed by `abi-design.md`: **the host never holds a function pointer obtained from the plugin past the call that produced it.** The v-table the plugin filled in `CarbonPluginV1` is read by the host at `entry` time, the function pointers are dispatched-from per call but never copied into long-lived storage outside the per-plugin record, and the per-plugin record is dropped before `dlclose`. This means dlclose really does decrement the refcount to zero, and the next dlopen sees a fresh library.

The forbidding-of-plugin-closures rule applies upward too: the plugin must not hand the host raw function pointers in any shape other than the v-table. The capability tokens, handles, and event subscriptions all use opaque IDs; nothing the host stores can outlive the plugin's `dlclose`.

This is why the plugin epic's guardrails (in `README.md`) say "no plugin-side closures captured by the host." It's not an aesthetic; it's what makes hot reload safe on Linux.

## What survives reload, what doesn't

The state model is documented in the SDK's lifecycle doc; restating here for completeness because it's the part plugin authors most often misunderstand:

- **Handle IDs are dropped.** Every live `Handle<T>` issued by the old plugin is released (the host iterates and calls each handle's `vtable.free` before `dlclose`). Any TS code holding a handle gets `kind: "stale_handle"` on the next operation. If the plugin reissues an equivalent handle after reload, it gets a different ID — the TS layer cannot assume continuity. This is intentional: a v1 file watcher and a v2 file watcher are not the same object even if their fields match.
- **Subscriptions persist from the TS side's view.** A TS subscription to `pluginname::events` stays subscribed across reload; the host bridges the new plugin's event stream into the same subscription. The new plugin doesn't get an automatic startup-replay; if it wants to emit a "I'm back" event on reload, that's the new plugin's choice.
- **Pending invokes are cancelled.** Anything in flight when reload starts gets `kind: "cancelled", data: { reason: "reload" }`. The TS layer typically retries.
- **Background tasks (`runtime.spawn`)** are cancelled at unload via the runtime's cancellation token. The new plugin starts fresh; nothing leaks from the old one.
- **State managed by `Persist`** survives if the plugin opted in and the schema magic still matches. Otherwise (no opt-in, or schema changed), the new plugin starts fresh and the inspector shows a one-line "schema changed; state dropped" warning.
- **The host's own state** (capability grants, handle ID counter, plugin-name table) survives unconditionally. The kernel doesn't reload itself when a plugin reloads.

The principle: hot reload preserves what's cheap to preserve and drops what's risky to preserve. Wrong-shape state crashing the new plugin would be worse than starting fresh; that's why the `Persist` schema check is strict.

## The 3-panic-in-60s quarantine rule

Plugins panic. Sometimes they panic under conditions the developer didn't think to test. Sometimes a hot reload introduces a regression that crashes the plugin during its own `on_ready`. Sometimes the developer is editing the source and saves a half-finished function that immediately panics on first call.

The naive policy — "the plugin panicked, unload it" — is too aggressive. A panic in one command (the developer typo'd `unwrap` on a `None` while editing) shouldn't take down the whole plugin; it should fail that command and let the next command try. The plugin author wants to fix the bug in the editor and save again, not chase a "plugin unloaded" message every time.

The opposite policy — "panics are caught and discarded" — is too permissive. A plugin in a panic loop spams the log, eats CPU on retry, and confuses the developer about whether their fix actually worked.

The middle policy, lifted from the SDK doc and the security reference: **3 panics in 60 seconds, then quarantine.** Concrete:

- Every panic from a plugin callback is caught at the FFI boundary (`catch_unwind` in Rust; the SDK wraps every callback). The current command's reply is `kind: "internal"` with the panic message redacted in release.
- The host increments a per-plugin panic counter and timestamps the panic.
- If the count reaches 3 within a 60-second sliding window, the plugin transitions to `quarantined`. All future commands return `kind: "quarantined"` immediately; the panic counter freezes; the plugin stays loaded but inactive.
- The plugin can be un-quarantined three ways: a successful hot reload (which is the common case — the developer fixes the bug, saves, the new build replaces the broken one); an explicit `carbon plugin reset <name>` CLI command (for cases where the plugin's source didn't change but the developer wants to retry); or a host restart.
- The inspector shows quarantine state prominently. A red badge next to the plugin name in the devtools panel; an explanatory log line ("plugin foo quarantined after 3 panics in 60s; reload to resume").

A panic from `entry` or `on_ready` is special — it's an init failure, not a steady-state panic. The plugin doesn't load at all; the count starts at 0 next time. This means a plugin author who's still bringing up a brand-new plugin doesn't accidentally quarantine themselves on the first iteration; they get clear "plugin failed to load: <reason>" errors instead.

The 3-in-60s number is the SDK doc's recommendation. It's tunable via `plugin.toml` if a plugin really wants different policy (`[runtime] quarantine_threshold = { count = 5, window_seconds = 30 }`), but the default is what every plugin should use.

## The watch-the-build-artefact part

The kernel's hot-reload watcher is an mtime poll on `target/release/<plugin>.dll` (or whatever the plugin's `[build]` section in `plugin.toml` declares as the build output). It runs at 4 Hz (every 250 ms) — fast enough that the user-perceived latency from save-to-rebuild-to-reload is dominated by the cargo build, not by the watcher's polling interval.

Polling rather than file-system events because:

- Cargo writes the `.dll` non-atomically on Windows (it writes, fsyncs, then renames the temp); a true file-system event-listener can fire on the temp file's creation, the rename, and the post-rename modification. Polling mtime sees one transition.
- The file-system event APIs differ across platforms in edge-case behaviour (network mounts, antivirus quarantine, WSL filesystem-bridging). Polling is platform-uniform.
- 4 Hz is cheap. The cost of opening the file's mtime is on the order of microseconds; doing it four times a second is invisible.

The watcher's debounce is 250 ms after a detected mtime change before the reload fires. Why: `cargo build --release` on Windows often writes the file twice (the linker writes a temp; renames into place; sometimes adjusts permissions which bumps the mtime again). 250 ms is enough to coalesce these into a single reload. The visible save-to-reload-start latency includes this debounce, but the overall budget (under 500 ms total) absorbs it comfortably.

If a plugin author has multiple linked-output paths (rare; some plugins ship a Rust `cdylib` plus a sidecar `.dat` file), the watcher tracks the primary `.dll` only. Sidecar files that change without the `.dll` changing don't trigger a reload; the plugin is expected to either bundle them via `include_bytes!` or watch them itself.

## Why production builds disable hot reload

Two reasons, both from `loader-hardening.md` and the security source:

**Hot reload is a code-execution channel.** The whole shape of hot reload is "the host watches a file and, when it changes, loads new code." In dev, that's the developer's own code on their own machine — fine. In production, it's an attack surface: an attacker who can write to the user's plugin directory gets their code loaded next time the host notices. The kernel's anti-rollback counter (`signing-and-trust.md`) catches the case where the attacker downgrades to an old signed plugin; the signature check catches unsigned tampering. But the *hot-reload mechanism itself* — "load whatever's there now" — is precisely the discipline an attacker would want, and our cleanest defence is to not run it in production.

**Hot reload's failure modes are dev-shaped, not production-shaped.** Drop-state hot reload is fine when the developer is iterating and expects state loss. In a production app, "your plugin's state was silently dropped because the binary changed on disk" is a confusing user-visible event nobody asked for. Production updates go through `09-distribution-and-updater/`, with explicit user consent and a real version number.

The disable mechanism: a Cargo feature `dev-hot-reload`, on by default in dev builds (`cargo run` from carbon-mini's package), off in release builds (`cargo build --release` produces a binary with the watcher entirely compiled out). The watcher code, the debounce timer, the temp-copy logic, the panic-quarantine reload exemption — all of it is `#[cfg(feature = "dev-hot-reload")]` so the production binary has zero bytes of hot-reload machinery in it. This also helps the binary-size budget: hot-reload code is real bytes that don't belong in the 1.5 MB kernel.

## Mapping onto the v-table

Per `abi-design.md`, the lifecycle hooks (`on_ready`, `on_suspend`, `on_resume`, `on_unload`, `persist_save`, `persist_load`) are slots in `CarbonPluginV1`. The plugin's `entry` fills them in — or leaves them as null pointers, which the host treats as "no implementation, skip." Hot reload uses `persist_save`/`persist_load` directly; the rest of the hooks fire in their normal lifecycle positions during the reload.

The host's reload state machine is straightforward:

```
       Ready ──► Reloading ──► Unloaded ──► Loading ──► Ready'
         │ (file change)  │ (persist_save)│ (dlclose)│ (entry+on_ready)
         │                                                │
         │      panic during reload at any step            │
         └────────────────────────► Quarantined ◄──────────┘
```

Panics during reload itself (entry returns nonzero, `persist_load` errors, `on_ready` panics) put the plugin into quarantined state, with the old plugin's state already torn down. The user sees "plugin reload failed" in the inspector; the next save attempts a fresh reload from the new build artefact.

## What this costs in code

The hot-reload feature is bounded engineering work:

- The watcher and debounce timer: ~200 lines.
- The temp-copy loader on Windows + cleanup logic: ~150 lines.
- The reload state machine + lifecycle wiring: ~300 lines.
- The panic counter + quarantine policy: ~100 lines.
- The `Persist` derive macro (phase 2): ~400 lines including the schema-magic prefix code.

Total: about a person-week for phase 1, two person-weeks total including phase 2. The expensive part is testing — every reload path needs an integration test that exercises the actual `dlopen`/`dlclose` cycle on each platform, including the Windows file-lock path. Plan for two more weeks of test infrastructure.

## What this looks like to the plugin author

The plugin author's view, end to end:

1. They run `carbon dev` once, at the start of their session.
2. They edit their plugin's source. Save.
3. `cargo build --release` runs (either via `cargo-watch`, or via the kernel's built-in `carbon plugin watch` subcommand which combines watch + build into one process).
4. The host's plugin-watcher notices the new artefact; reloads the plugin; emits a lifecycle event.
5. The inspector flashes a small "reloaded" badge next to the plugin's name. The terminal shows a one-line "carbon-clipboard reloaded in 412 ms."
6. The plugin author tries the change in the running app. It works, or doesn't. If it doesn't, they edit again.

If they have `Persist` implemented and the change was schema-compatible, their state survives. If not, they see a "state reset" badge on the lifecycle event and the plugin starts fresh. Either way, no host restart, no losing the app's other state, no manual intervention.

This is the bar Flutter set in 2018 and that's been the reference for "hot reload should feel like" ever since. The work in this brief is what gets us there for native plugins.

## Open sub-questions

1. **What's the precise sliding-window data structure for the panic counter?** A ring buffer of timestamps is simple; a token bucket scales better if we add per-cap-handle policy later. Either works; pick one.
2. **Does `carbon plugin reset <name>` re-run `on_ready` against the existing in-memory plugin, or force a full dlclose+dlopen cycle?** Probably the latter — "reset" should be a clean restart, not a partial state-machine poke. But it's worth being explicit so the SDK macros and the host code agree.
3. **How do we avoid race conditions between the watcher's "file changed" and cargo's "still writing the file"?** The 250 ms debounce mostly covers it, but the truly safe answer is to check the file's size+hash settled (no further changes during a 50 ms re-poll) before triggering. Worth deciding now whether we ship the full settled-check or trust the debounce.
4. **What's the policy when `persist_save` itself panics?** The simple answer is "the reload falls back to fresh init, log the panic." The subtle answer is "the old plugin is now in an inconsistent state — should we still call `on_unload`?" Probably yes; `on_unload` should be panic-tolerant of any prior state. Document this contract in the SDK.
5. **Cross-process hot reload for tier-2 plugins (subprocess sandboxing, when it lands at v1.5).** Killing the subprocess and respawning is trivial; preserving state via `Persist` works the same way as in-process. But the file-lock-on-Windows discipline is different (the subprocess holds the lock, not the host). Worth specifying once tier-2 ships.

# Plugin Model Evolution

v1 has Rust and Zig plugins, process-isolated, ABI v1. v2 keeps that floor and tiers the model up and down.

## 3.1 WASM plugin tier (zero-trust extensions)

**Goal.** A user installs a third-party plugin without auditing its source.

**What ships.**
- `plugin.toml` gains `kind = "wasm"`. The artefact is a single `.wasm` module conforming to a Wasm Component Model interface generated from the same `plugin.toml` schema.
- Engine embeds `wasmtime` (Rust) with epoch-based interruption and per-instance memory limits.
- WASM plugins get the *same* command/event/handle API as Rust plugins, but every capability is enforced by the host (the wasm has no access to syscalls except via host functions).
- `carbon plugin add` defaults to WASM when both kinds are published; users opt in to native via `--native`.

**Why now.** v1 had to prove the ABI surface against real OS code first. With Rust/Zig stable, WASM is a re-targeting of the same surface to a sandboxable runtime.

**Risks.**
- Performance: Wasmtime calls are ~3x v1's process-isolated FFI. Mitigation: batch (item 1.2) absorbs much of it; perf-critical plugins stay native.
- Capability creep through host functions. Mitigation: every host function has a capability key; the manifest binds them.

**Effort.** L.

## 3.2 JS plugins for trivial cases

**Goal.** A plugin that's "wrap an HTTP API and expose three commands" doesn't need a Rust toolchain.

**What ships.**
- `kind = "js"` in `plugin.toml`. The plugin runs in a worker isolate inside the engine, not in the renderer.
- API mirrors the Rust SDK: `defineCommand`, `defineEvent`, `Handle<T>`. No process boundary; capability checks still apply at the host.
- Use cases: thin REST wrappers, telemetry exporters, glue for a node-api binding.
- Restriction: JS plugins cannot expose `draw` blocks (those need the engine thread). They can only expose data commands.

**Why now.** The plugin surface is stable; the ergonomic floor for "I just want to call fetch" is too high in v1.

**Risks.** Two plugin runtimes (worker isolate + main snapshot) increase test matrix. Mitigation: the JS plugin runtime is a thin wrapper over the existing worker pool.

**Effort.** M.

## 3.3 Plugin-to-plugin permission delegation

**Goal.** Plugin A can authorise plugin B to call command X under A's capabilities, without B holding those capabilities itself.

**What ships.**
- `Context::delegate(target_plugin, command, scope)` returns a one-shot delegation token.
- Token is a signed (engine ed25519) blob: `(grantor, grantee, command, scope, exp)`.
- Engine verifies on use; tokens are non-transferable, single-use unless `multi = true`.
- DSL: `using grant = a.delegate("fs.readDir", "/home/user/projects") { await b.scan(grant) }`.

**Why now.** A real plugin ecosystem has composition. Without delegation, every plugin re-requests its own capabilities and the user's consent UI fires N times.

**Risks.** Delegation as a privilege escalation channel. Mitigation: a plugin can only delegate capabilities that *it* holds; the lockfile pins the maximum reachable capability set.

**Effort.** M.

## 3.4 Hot reload of plugins without engine restart

**Goal.** `cargo build` in a plugin folder triggers a swap; the user keeps their app state.

**What ships.**
- Plugins implement the `Persist` trait (already in the v1 SDK as a stub) — `serialize_state` / `deserialize_state` over a versioned struct.
- On reload, the engine drains in-flight calls, snapshots state, terminates the old process/instance, spawns the new one, restores state, replays in-flight calls.
- Handles are renumbered transparently — clients see the same handle ID, the engine maps to a new internal one.
- `carbon dev --hot-plugins` watches plugin source and triggers reload automatically.

**Why now.** v1 polish checklist explicitly defers hot reload. The `Persist` trait was added precisely to land it in v2.

**Risks.** State migration across breaking schema changes. Mitigation: `Persist` carries a schema version; mismatched versions fall back to cold restart with a warning.

**Effort.** L.

## 3.5 Plugin source-map debugging across the FFI boundary

**Goal.** A breakpoint in TS, the debugger steps into the Rust plugin, then back out, with stack traces that span both.

**What ships.**
- Engine emits CDP-shaped (Chrome DevTools Protocol) `Debugger.scriptParsed` events that include source maps for both the JS bundle and a virtual `carbon-plugin://<name>` source for native plugins.
- For Rust/Zig: the plugin DWARF symbols are resolved via the engine's symbolicator; CDP frames show file/line in `.rs` / `.zig`.
- For WASM: standard wasm DWARF works as-is.
- For JS plugins: the worker isolate is a normal CDP target, just attached.

**Why now.** Devtools v2 (item 6) needs CDP shaping anyway; FFI source maps are the highest-value early use of that surface.

**Risks.** Cross-language step-in is platform-specific (LLDB vs WinDbg shapes). Mitigation: ship a `carbon trace --attach` wrapper that abstracts the host debugger.

**Effort.** L.

## 3.6 Tier summary

| Tier | Trust | Perf | Capability gate | Use case |
|---|---|---|---|---|
| Rust / Zig (v1) | High (audit before install) | Best | Manifest declared | OS APIs, perf-critical |
| WASM (v2) | Zero-trust | ~3x slower than native | Host-enforced, no syscalls | Third-party marketplace default |
| JS (v2) | Mid (worker-isolated) | Worker-bound | Manifest + worker sandbox | Thin API wrappers, glue |

# 05 — Hot Reload and ABI

## A. JS hot reload

**Problem.** Editing a `.tsx` file should produce a near-instant update
in the running app, ideally preserving component state. Solid+Vite
already do this in a browser; in Carbon the hot module is loaded into
the engine's JS realm and must coordinate with native nodes that the
old module created.

**Prior art.**
- *Vite HMR* — module-level invalidation; framework integrations
  (`solid-refresh`, `react-refresh`) preserve component state.
- *React Native Fast Refresh* — function-component preservation by
  identity; class state lost.
- *Flutter Hot Reload* — Dart VM swaps method bodies; widget state
  preserved if shape is unchanged.

**Options.**
1. *Module-level reload only.* Replace the JS module; tear down all
   components in its scope and rebuild. Simple; loses state.
2. *Component-level refresh.* Track each component instance; on reload,
   match by registered identity, swap body, preserve signals declared
   inside. Mirrors solid-refresh.
3. *Identity-preserving reload with explicit boundaries.* Components
   marked `@hmr` keep state; everything else tears down. Predictable;
   manual.

**Recommendation.** Option 2 by default with option-3 escape for
correctness-critical components. Char owns the component table;
identity by source-position id (file path + ordinal) is what
solid-refresh uses and works.

**Effort.** M.

## B. Plugin reload

**Problem.** A native plugin lives in a `.dll`/`.so`/`.dylib` loaded by
the engine. Reloading it means unloading the old one (releasing its
handles, stopping its threads), loading the new one, and re-binding the
JS-side typed wrappers.

**Prior art.**
- *DioxusLabs subsecond / cargo-watch + reload patterns* — work, with
  caveats.
- *Bevy hot-reloading systems* — research-grade, ABI fragility.
- *Erlang code-loading* — first-class hot code reload; designed in from
  day one.

**Options.**
1. *No plugin hot reload.* Restart the app on plugin changes. Honest;
   slow.
2. *Plugin reload with state migration callback.* Plugin exposes
   `before_unload(state) -> bytes` and `after_load(bytes) -> state`.
   Author opt-in; type-safe across versions if author writes a
   migration.
3. *Plugin reload with capabilities only — state lost.* All in-flight
   `using` handles invalidated, JS side notified, components retry.
   Simpler than 2; still useful in dev.

**Recommendation.** Option 3 in dev mode; option 1 in prod (no plugin
reload at all in production). Option 2 is too much engineering to be
worth it for the dev-loop benefit.

**Open questions.**
- When a plugin reloads, do its `native signal` subscriptions
  re-establish automatically? Almost certainly yes — the JS side
  already owns the subscription record.
- What happens to `worker fn` calls in flight when their plugin
  reloads? Cancel and surface an error.

**Effort.** M.

## C. Engine reload

**Problem.** Editing the engine itself (Rust code) means rebuilding it.
This is the slowest loop — minutes for a clean Rust build. The question
is what we can do to make it not the default loop.

**Prior art.**
- *Tauri* — `cargo run` rebuild; Tauri 2.0 dev mode keeps the webview
  alive across rebuilds when possible.
- *Bevy* — `cargo watch` patterns; some experimental dylib reload.
- *Rust subsecond / `cargo-rerun`* — research.

**Options.**
1. *Full restart on engine change.* The status quo for almost everyone.
2. *Engine-as-dylib loaded by a thin shim.* The shim survives; engine
   dylib reloads. State survival depends on what lives in the shim.
3. *Stable engine, all dev iteration in plugins/JS.* Treat the engine
   as a binary you rarely touch; iterate at the plugin/JS layer with
   their faster loops.

**Recommendation.** Aim for option 3 as the cultural answer: most
users never rebuild the engine. Option 2 is interesting for engine
contributors but not on the critical path.

**Effort.** Option 3 is policy, not code; option 2 is L.

## D. Rust ABI instability

**Problem.** Rust does not have a stable ABI. Two crates compiled with
different rustc versions cannot reliably exchange `Vec<T>`. A plugin
SDK that ships precompiled plugins is therefore stuck on `extern "C"`
boundaries with hand-written marshalling, OR pinned to one rustc
version.

**Prior art.**
- *Rustc itself* — `rustc-driver` is famously unstable.
- *PyO3*, *neon* — use C ABI for the host boundary.
- *abi_stable crate* — partial solution: stable layouts via `#[repr(C)]`
  wrappers and a versioned vtable.
- *WebAssembly Component Model* — ABI explicitly designed for this
  problem; pay the WASM cost.

**Options.**
1. *Pin rustc per Carbon release; plugins must match.* Rigid; predictable.
2. *C ABI only at the boundary, with `bincode`/`postcard` for complex
   args.* Slow per call; works across compiler versions.
3. *abi_stable-style versioned vtables.* Middle ground.
4. *WASM Component Model for plugins.* ABI-stable by design; cost is
   WASM overhead and limited host bindings today.

**Recommendation.** Option 2 as the contract; runtime-fast operations
(hot path) use C ABI directly with manually-laid-out structs. Revisit
option 4 (WASM components) for third-party plugin distribution once
the ecosystem matures (wasi-preview3 at minimum).

**Effort.** Option 2 is M. Option 4 is multi-quarter when adopted.

## E. Zig story

**Problem.** SDK templates exist for both Rust and Zig. Zig has a
stabler ABI than Rust (closer to C) but its own evolving language.

**Options.**
1. *Zig speaks the same C ABI as the Rust plugins.* Both targets
   produce a `.dll` exposing C-compatible exports. Symmetric; smallest
   matrix.
2. *Zig as a thin wrapper around the C SDK.* Zig is documented as "C
   ergonomics for plugin authors who don't want Rust." No special path.
3. *Zig-native types.* Zig SDK exposes idiomatic Zig types; bridge code
   converts to/from C ABI internally. Most pleasant for Zig users; more
   surface to maintain.

**Recommendation.** Option 1 in v1. Treat Zig as "another consumer of
the C ABI" — keep both languages first-class with no special pleading.

**Effort.** S (mostly testing).

## F. Carbon's compatibility promise

**Problem.** Users need to know what they're committing to.

**Recommended promise (draft).**
- *DSL syntax* — semver-stable, breaking changes only on majors.
- *`@carbon/runtime` JS API* — semver, additive minors.
- *Plugin C ABI* — versioned; engine refuses to load plugins with a
  newer major.
- *Rust internal types* — explicitly unstable; not part of the promise.
- *`plugin.toml` schema* — semver, plus a minimum-version field.
- *Engine binary protocol (IPC)* — versioned per engine release;
  forward-compatible within a minor.

**Effort.** Doc only; S.

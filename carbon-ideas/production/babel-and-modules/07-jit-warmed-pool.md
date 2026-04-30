# 07 — JIT-Warmed Plugin Pool

## Problem

Cold plugin starts dominate latency on the first build. Even with caches and parallelism, every `carbon dev` start re-imports plugins, re-compiles WASM, re-warms V8 — costs that compound across plugins. Vite's pre-bundling and esbuild's `--watch` exist precisely to keep these costs paid once.

## The technique

Keep plugin runtimes *alive across rebuilds*, not just within a single build. The `carbon dev` daemon owns:

1. A pool of **V8 isolates** (via `deno_core` / `rusty_v8`) for JS plugins.
2. A pool of **Wasmtime instances** for WASM plugins.
3. A set of **dlopen'd `.node` modules** for native plugins.

On each rebuild, plugins are *re-applied*, not re-loaded. The AST is shipped through the existing instances. JIT-compiled JS is already hot. WASM is already compiled. Native code is already mapped in.

## V8 isolate specifics (`deno_core` / `rusty_v8`)

- An isolate is V8's unit of heap isolation — separate heap, separate GC, but shares the V8 platform. Cheap (~1 ms) to create, cheap (~0.05 ms) to enter.
- One isolate per plugin (or per plugin class) keeps plugin state independent.
- Snapshotting: `deno_core` supports startup snapshots — pre-serialize the post-import heap of a plugin once, then `Isolate::new_with_snapshot` to skip re-parsing on every cold start. This is what makes `deno` itself launch fast.
- Capability gating happens at op (host-function) registration time — the isolate gets only the ops its capability set permits.

```rust
// pseudocode for the JS plugin runtime
struct PluginIsolate {
    runtime: deno_core::JsRuntime,
    transform_fn: v8::Global<v8::Function>,
    last_used: Instant,
}

impl PluginPool {
    fn run(&mut self, plugin_id: PluginId, source: String, ctx: Ctx) -> Result<String> {
        let iso = self.isolates.entry(plugin_id).or_insert_with(|| spawn(plugin_id));
        iso.last_used = Instant::now();
        // call iso.transform_fn with (source, ctx)
        iso.invoke(source, ctx)
    }

    fn evict_idle(&mut self, idle_for: Duration) {
        self.isolates.retain(|_, iso| iso.last_used.elapsed() < idle_for);
    }
}
```

## Comparison to esbuild --watch and Vite pre-bundling

### esbuild --watch

- Keeps the esbuild process alive.
- Caches parses internally.
- Plugin JS code: re-imported on every rebuild *if* the plugin file changes; otherwise the imported value is reused.
- No isolate model — esbuild plugins run in the host Node process; trust is total.
- Cold start of `--watch`: ~50–100 ms of esbuild + ~50–500 ms of plugin imports.

### Vite pre-bundling (`optimizeDeps`)

- Runs esbuild on `node_modules` deps once at startup, caches the result in `node_modules/.vite/deps`.
- Subsequent dev requests serve pre-bundled deps directly; no per-request transform.
- Doesn't keep plugin isolates warm — Vite's plugin instances live for the dev-server lifetime, but they're plain Node objects in the host process.
- Cold start: dominated by `optimizeDeps` (one-time per dep set change).

### Carbon's intended model

- Combines both: pre-compile WASM plugins like Vite pre-bundles deps, and keep isolates/Wasmtime instances warm like esbuild's long-lived host process.
- Adds a tier neither has: **isolated, capability-gated, long-lived JS plugin runtimes**. Closest comparable is Deno's worker model.

## Lifecycle

```
carbon dev start
  ├── Load plugin manifest (from carbon-plugins.lock)
  ├── For each plugin:
  │     ├── runtime: native    -> dlopen, cache symbol table
  │     ├── runtime: wasm      -> Wasmtime compile (use precompiled .cwasm if present), instantiate
  │     ├── runtime: js        -> spawn isolate, snapshot if first time, restore from snapshot otherwise
  │     └── Register capability gates per plugin
  ├── Build #1 (cold): plugins applied, results cached
  ├── File change -> Build #2: plugins re-applied to changed files, no plugin reload
  ├── Plugin file change (hot-reloadable plugins) -> reload that plugin's isolate only
  └── carbon dev stop -> dispose all instances
```

## Memory budget

- Each V8 isolate: ~3–8 MB heap baseline + plugin-specific.
- Each Wasmtime instance: ~1–4 MB.
- Each native `.node`: a few hundred KB of code + plugin's allocated state.

Ten plugins ≈ 50–100 MB resident. Configurable cap; idle-evict after 10 minutes (`evict_idle`) to keep the daemon polite on dev machines.

## Hot reload

Plugins that declare `carbon.hotReloadable: true` can be reloaded mid-session when their source changes. The reload disposes the isolate/instance, re-instantiates from the new artifact, and replays plugin init. Files transformed by the old version of the plugin are invalidated in the cache (the cache key includes plugin version + artifact hash, so this is automatic).

Plugins without `hotReloadable` require a daemon restart to update — same model as Cargo plugins or VS Code extensions.

## Realistic numbers

| Scenario | Cold path | Warm path | Notes |
|---|---|---|---|
| First `carbon dev` after install | ~500 ms plugin init | n/a | Includes WASM precompile; once-per-version |
| Daemon restart | ~80 ms (snapshots restored) | n/a | Cached precompiles |
| Edit a single file | ~5–20 ms | ~5–20 ms | Plugin already warm; only the file is reprocessed |
| Edit `carbon.config.toml` | Daemon reload (~80 ms) | n/a | Plugin set may have changed |

These are roughly Vite/esbuild numbers, achieved while *also* sandboxing plugins.

## Recommended direction

- **v1.2:** ship Wasmtime instance pool with `Engine::precompile_module` caching. Lowest-hanging.
- **v2.0:** ship V8 isolate pool via `deno_core`. Bigger lift; biggest payoff for community plugins authored in JS.
- **Always:** keep native `.node` modules dlopen'd for the daemon lifetime; never `dlclose` mid-session.

## Open questions

- Single-process daemon vs multi-process (one process per plugin)? Multi-process is more robust (a crashing plugin doesn't take the daemon) but ~10× more expensive per plugin. Probably single-process v2, multi-process opt-in for untrusted plugins.
- How to handle plugins that mutate global state (set timezone, monkey-patch `console`, etc.)? Isolate model contains them; native model does not. Document and lint.

## Effort sizing

Wasmtime pool + precompile cache: 1 dev-week. V8 isolate pool with snapshots: 3–4 dev-weeks. Hot-reload plumbing: 1 dev-week. Total: ~6 dev-weeks for the full warmed-pool stack, deferrable to v2.

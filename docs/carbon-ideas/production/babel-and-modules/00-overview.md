# 00 — Overview: Babel Optimization & Node-Modules Plugin Ecosystem

## Synthesis

Carbon today couples a Babel pipeline (`@carbon/babel-plugin-dsl`, `babel-preset-char`) to a Rust + Zig native plugin SDK. Two pressures act on this design simultaneously:

1. **Latency pressure (Topic A).** Every keystroke in `carbon dev` walks the DSL through Babel. Babel's parser and traversal are 10–50× slower than SWC/Oxc on equivalent workloads. For a 200-file project this is the difference between a 90 ms and a 2.5 s rebuild — perceptible vs invisible.
2. **Ecosystem pressure (Topic B).** Native plugins are correct for the SDK's most demanding tier (renderers, codecs, layout engines), but the discoverability and authoring surface of npm (~3M packages) is a force multiplier Carbon cannot ignore. A native-only plugin world is a small world.

The thesis of this dossier: **Carbon should not migrate off Babel in one shot, and should not adopt Node plugins in one shot**. Both transitions are phased, both pivot on a single shared substrate — **WASM as the universal plugin ABI** — and both can be staged so that early bets do not block later refactors.

## Recommended bets (risk-ordered)

| # | Bet | Risk | Payoff | Phase |
|---|-----|------|--------|-------|
| 1 | Add a content-hashed per-module DSL cache keyed on `(source_hash, plugin_version, dsl_spec_version)`. | Low — pure addition, invalidation is local. | 5–20× warm-rebuild speedup before any rewrite. | v0.x next minor |
| 2 | Move the **JS-output pass** off Babel onto SWC (`@swc/core`) while keeping the DSL pass on Babel. | Low–medium — SWC's transform is mature; source-map composition is the only sharp edge. | 3–5× cold rebuild speedup; near-free. | v1.0 |
| 3 | Define `carbon-plugin` package shape in `package.json` (`carbon` field) and ship a unified resolver (`carbon plugin add` resolves npm, carbon-registry, git). | Medium — DX surface; lockfile design must be right first time. | Unlocks the npm ecosystem. | v1.1 |
| 4 | Ship WASM plugin host (Wasmtime) as the **second** plugin tier alongside native. Allow Rust+`napi-rs`/`wasm-bindgen` and AssemblyScript authoring. | Medium — Wasmtime embedding, capability gating. | Sandboxed, cross-platform plugins; a single binary works on every OS. | v1.2 |
| 5 | Port the DSL visitor set to a **native Rust plugin** built on `swc_core` and `oxc_ast`, distributed via `napi-rs` prebuilds + a WASM fallback. | High — the DSL spec must be frozen enough to commit a Rust port; ABI churn risk. | 20–50× DSL pass speedup; eliminates Babel from the hot path. | v2.0 |
| 6 | Long-lived **JIT-warmed isolate pool** (`deno_core` / `rusty_v8`) for JS-only plugins, surviving across rebuilds. | Medium — process model complexity. | Vite-class watch-mode latency for JS plugins. | v2.x |
| 7 | Capability-gated plugin manifest + Sigstore/npm-provenance verification for the trust boundary. | Medium — policy design is the hard part, not the code. | Defensible supply-chain story. | v1.2 alongside #4 |

## Why this order

- **Caching first** because it's a strict superset improvement: even after the eventual Rust port, content-hashed caching still applies. No wasted work.
- **Output-pass migration second** because SWC-as-printer is essentially a drop-in. Babel's `@babel/generator` is a known hot spot; replacing it leaves the visitor authorship surface (where Carbon's IP lives) untouched.
- **Resolver third** because the *moment* Carbon admits node packages, lockfile shape is forever. Get it right before momentum builds.
- **WASM host fourth** because it is the lowest-bar way to admit non-native plugins safely. It also becomes the distribution target for the v2 Rust DSL plugin's fallback path.
- **Native Rust DSL plugin fifth** because it requires the DSL spec to be frozen. Premature porting locks in a half-baked spec.
- **Isolate pool sixth** because it is a watch-mode optimization on top of a working system, not a foundation.
- **Trust last among foundational items** only because nothing dangerous is loaded before #4. From the moment WASM plugins ship, trust is non-optional.

## Cross-topic insights

- **WASM is the keystone.** It is simultaneously (a) the migration target for Babel plugins (SWC-WASM, Oxc-WASM), (b) the distribution format for sandboxed npm-published Carbon plugins, and (c) the cross-platform fallback for the eventual native Rust DSL port. Designing the WASM host carefully serves all three.
- **`napi-rs` is the bridge.** A Rust plugin that targets `napi-rs` can be published to npm with prebuilt binaries, consumed by Node tools, *and* loaded directly by Carbon via N-API symbols — collapsing the two ecosystems into one authoring story.
- **Source maps are the silent killer.** Every additional pass (DSL → output transform → bundler) compounds source-map error. Plan composition (`mozilla/source-map`'s `SourceMapConsumer.applySourceMap`) before plumbing.
- **Babel is not the enemy.** It is correct, ergonomic for visitor authorship, and battle-tested. The goal is *to use Babel for what it's good at* (small, complex, semantic rewrites) and replace it where it's slow (parsing the world, printing the world).

## Open punchlist

1. Decide: cache directory layout — `.carbon/cache/dsl/<hash>.js+map` vs sqlite-backed (Bun-style). See `02`.
2. Decide: SWC vs Oxc for the output pass. SWC is mature; Oxc is faster but younger. See `01`.
3. Decide: WASM ABI — component-model vs raw exports. Component model is the future but Wasmtime support is still settling. See `04`.
4. Decide: lockfile schema for `carbon-plugins.lock`. TOML vs JSON; integrity hashes; provenance fields. See `09`.
5. Decide: capability vocabulary. `fs.read:<path-glob>`, `net.connect:<host>`, `proc.spawn`, etc. See `08`.
6. Spec the DSL stably enough to commit a Rust port. Today the spec lives partly in tests; it needs a written grammar and a conformance suite before v2.

## One-line summary at end of dossier

Files written: `00-overview.md`, `01-babel-where-time-goes.md`, `02-babel-migration-strategy.md`, `03-babel-incrementality.md`, `04-node-plugin-model.md`, `05-native-bridges.md`, `06-fast-babel-plugins.md`, `07-jit-warmed-pool.md`, `08-supply-chain-and-trust.md`, `09-resolver-and-dx.md`.

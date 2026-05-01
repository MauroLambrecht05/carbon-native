# 05 — Build pipeline

This epic is about the machinery that turns a developer's TSX source files into the bytecode bundle the kernel actually runs. Not the kernel; not the plugin loader; not what the developer types in their editor — the part in the middle that takes JSX, lowers a small set of DSL constructs, strips TypeScript, desugars JSX into reactive primitives, gathers asset references, computes a capability lockfile, packs everything into QuickJS bytecode, and LZ4-compresses the result into a `.qbc.zst` file. That `.qbc.zst` is what `carbon-mini.exe` `mmap`s on startup. Everything in this epic exists to produce that one file faster, more incrementally, and more deterministically than the pipeline does today.

## Why this is its own epic

The build pipeline is the thing the developer indirectly interacts with most. Every save in their editor triggers a rebuild. Every `carbon dev` run starts with a cold compile. Every `carbon build` for production redoes the work fully. If the pipeline is slow, the developer feels carbon-native as slow — even if the runtime is excellent and the binary is tiny. The dev-loop epic in `01-cli/dev-loop.md` describes the developer-facing latency targets (under 250 ms save-to-pixel for warm rebuilds, under 5 s cold for a 200-file project); this epic is where the engineering work that produces those numbers happens.

The pipeline also sits at the seam where most of the project's "interesting" decisions converge. The DSL (the subject of `06-dsl/`) is a set of analyses and rewrites that only happen because there is a build pipeline to host them. The capability system (`04-security-and-capabilities/`) gets its lockfile from the pipeline, derived from the `@needs` annotations the DSL pass collects. The asset pipeline computes content hashes at build time and rewrites the source. The plugin type generator emits `.d.ts` files that get fed to the developer's editor. None of those features ship without the pipeline; the pipeline is therefore where their performance and correctness budgets are spent.

The CLI epic (`01-cli/build-pipeline-integration.md`) describes the boundary between the CLI driver and the pipeline. That boundary is intentionally thin — the CLI is the orchestrator and process-lifecycle owner; the pipeline is "given inputs, produce outputs." This epic is about what the pipeline does on the inside of that boundary.

## What the pipeline does today

The actually-shipped pipeline (in `cli/src/index.ts`, plus `babel-plugin-dsl/`) goes:

1. The CLI walks the project for `*.tsx`, `*.ts`, `*.css`, and `*.svg` files.
2. For each file, Babel runs with two passes: a `babel-preset-typescript` strip, then `@carbon/babel-plugin-dsl` (the DSL visitors), then `babel-preset-solid` (Solid's JSX transform), then `babel-preset-env` (downlevel modern syntax). The output is a TSX-shaped string with the DSL constructs lowered and JSX rewritten into Solid's `template`/`createComponent` calls.
3. Bun.build takes the per-file outputs as virtual modules and bundles them into a single ESM blob, with tree-shaking and minification. External: a small set of `carbon:*` virtual modules that the runtime resolves at load.
4. A bytecode pass invokes QuickJS's `qjsc -c` to convert the bundled JS into QuickJS bytecode. This is the dominant runtime-side win — `qjsc -c` output deserialises in a single pass with no parsing, no AST construction, no eval. Cold startup of the bundle is in the few-millisecond range.
5. The bytecode is LZ4-compressed (via `lz4_flex`) and wrapped with a small header. The result is `.qbc.zst` — the format the kernel reads.
6. Side-effect outputs: the asset manifest (`.assets.json`), the capability lockfile (`carbon.permissions.lock`, derived from `@needs`), and the source map (composed across passes).

This works. It also is slow, has no warm cache, has no incremental graph, has no state-preserving HMR, and runs single-threaded per file. A 200-file project takes 8–16 seconds to cold-build; a single-file edit reruns the whole pipeline at roughly the same cost because there is no cache. Today's pipeline is approximately a Vite-style dev server with the bundler swapped to Bun.build and the output stage rerouted from "browser modules" to "bytecode + LZ4." It is correct; it is not yet fast.

## What the pipeline has to do at v1.0

The end state is more demanding. By v1.0:

- **Cold build on a 200-file project: under 5 seconds.** Today: 8–16 s. The cut comes from dropping `preset-env` and `preset-typescript` from Babel (because Bun's transformer already handles those, see `babel-future.md`), parallelising across a worker pool sized at `availableParallelism()-1`, and seeding the build cache from the previous run.
- **Warm build (cache hit on every file): around 10 ms.** This is the single biggest win in the entire roadmap — a 240× speedup over the cold path. The mechanism is `build-cache.md`: a content-addressed on-disk cache keyed by `blake3(source || dsl_plugin_version || dsl_spec_version || preset_options_hash)` with a filesystem-sharded layout. On a no-source-changes rebuild, the cache lookup costs ~50 µs per file and total wall-clock is ~10 ms for 200 files.
- **Edit-one-file warm rebuild: around 50 ms.** One cache miss for the changed file, 199 hits. The miss runs through the DSL pass and Bun.build's transformer; the hits return cached bytes. The CLI sends a reload signal; the kernel either swaps the bundle (current behaviour, ~200 ms repaint) or applies a state-preserving HMR (`reactive-hmr.md`, ~80 ms with state preservation). End-to-end save-to-pixel: under 250 ms, which is Flutter-class.
- **Signature-based incremental invalidation.** When a file's body changes but its public surface (named exports + their type shapes) doesn't, only that file rebuilds. Importers keep their cached output. This is the cheap subset of incremental compilation — not full incremental type-check, but enough to make 90% of edits feel instant.
- **State-preserving HMR for 80–90% of edits.** Per-component structural-hash; matching → swap function bodies and preserve the scope-graph attachments; mismatch → fall back to module swap. The component's signals, scroll positions, expanded panels, in-flight network requests survive a save. UI iteration goes from "5-second full reload" to "200 ms with state preserved."
- **Type generation: `plugin.toml → .d.ts` driven by `carbon plugin sync`.** Every plugin's commands, events, and config schema get walked (via `syn` for Rust plugins, Zig reflection for Zig plugins) and emit a TypeScript declaration file the developer's editor picks up. The capability surface stays in sync with the actual code by construction.
- **Asset pipeline: `asset()` resolves at build, BLAKE3-hashed, deduplicated.** Same image used twice in the source produces one entry in the bundle. A typo in the path is a build error pointing at the source line. Refuse assets larger than 16 MB with a clear error.
- **Sourcemap fidelity across all passes.** Composition via `@parcel/source-map` (Rust-backed, napi-rs, around 10× faster than `mozilla/source-map`). Property-tested in CI by picking a random byte in the final JS, walking the chain, and asserting the resulting source location is real.

## The bytecode shape stays settled

The runtime side of the pipeline — `.qbc.zst` as the deliverable, QuickJS bytecode as the format, LZ4 as the compressor — is settled and not relitigated in this epic. The kernel's loader is around 700 KB of `rquickjs` plus a few KB of LZ4 decompression. The mmap-and-deserialize path is fast in the absolute (single-digit milliseconds for a typical bundle) and the format is stable enough to commit to. None of this epic touches the runtime side.

What's open is the *production* side: how do you get from TSX to `.qbc.zst` faster, more incrementally, with better caching, and with a saner DSL pass that doesn't drag the whole pipeline through Babel.

## Files in this epic

- **`babel-future.md`** — **CHOICE.** The biggest open decision in the epic. Babel is correct but slow; SWC and Oxc are 20–50× faster on equivalent workloads. Today's pipeline is Babel for the DSL pass, Babel for TypeScript stripping, Babel for JSX transform, Babel for downlevel. Three of those four are duplicating work Bun.build already does. The choices: keep Babel for the DSL pass only and drop the other presets; swap the DSL pass to SWC via the WASM plugin runner; port the DSL pass to Rust on `swc_core` and ship as napi-rs prebuilds; or kill the DSL pass entirely. This is the exemplar exercise of "given Bun.build's transformer is SWC-class, what's left for Babel to do?"

- **`bundler-choice.md`** — **CHOICE.** Three docs in the source material disagree: one says esbuild, one says SWC, one assumes Bun.build. The disagreement turns out to be apparent rather than real once you notice that Bun's transformer is itself SWC-class. The convergent answer is "Bun.build with the right transformer settings is the SWC output pass, for free." This file lays out why and what the trade-offs against esbuild and Rolldown look like.

- **`build-cache.md`** — feature brief. The single biggest dev-loop win in the entire roadmap. Cache key is `blake3(source || dsl_plugin_version || dsl_spec_version || preset_options_hash)`. Cache value is `{code, map, metadata}` as a single bincode/MessagePack blob. Filesystem-sharded layout under `.carbon/cache/dsl/<key[0..2]>/<key>.bin`. In-memory LRU as the hot layer. Eviction by age and size cap. Property tests for invalidation correctness. 240× warm rebuild speedup.

- **`incremental-graph.md`** — feature brief. Worker pool sized at `availableParallelism()-1`. Module graph with `content_hash`, `output_hash`, and `exports_signature` per node. Signature-based invalidation: edit a function body and only that file rebuilds; edit a function signature and importers rebuild transitively. Sourcemap composition via `@parcel/source-map`. Persistence to disk on clean shutdown; rehash-and-rehydrate on startup.

- **`reactive-hmr.md`** — feature brief. The mechanism that takes UI iteration from "5 s full reload" to "200 ms with state preserved." Per-component structural-hash. Match → swap function bodies, preserve scope-graph attachments. Mismatch → fall back to module swap. Last resort: full reload with a banner. The hash covers signal subscription shape, prop shape, and effect topology — not the function body.

- **`asset-pipeline.md`** — feature brief. `asset("./logo.png")` resolves at build time. The visitor matches a literal-string call, `stat`s the file, BLAKE3-hashes the content, records in the asset graph, and rewrites the call to `__asset("a3f9c1b2d4e5f607")`. Bundle layout: `dist/assets/<hash>.<ext>` plus `.assets.json`. The runtime resolves a hash to an `mmap`'d region. Refuse assets over 16 MB. Same content used twice has one bundle entry.

- **`type-generation.md`** — feature brief. `plugin.toml → .d.ts` driven by `carbon plugin sync`. The generator walks every `plugins/<name>/plugin.toml`, uses `syn` (for Rust plugins) or Zig reflection (for Zig plugins) to get the actual type shapes, maps via a fixed table to TypeScript, and emits `.carbon/types/plugins/<name>.d.ts`. The tsserver plugin in the VS Code extension picks up these files for autocomplete and diagnostics. Cross-references `01-cli/plugin-subcommands.md` for the CLI verb and `04-security-and-capabilities/` for the capability-drift check.

## What's deliberately not in this epic

- **The textual preprocessor in the current DSL.** That's `06-dsl/textual-preprocessor.md`. The decision there is settled toward "remove" — the preprocessor (the regex-based labelled-statement rewriter that lets the parser accept `draw F() {}` and `native fn x = a.b`) is the only non-AST step in the pipeline and the only thing blocking a future SWC/Oxc port of the DSL pass. Once that's gone, every pass in the pipeline operates on a real AST. This epic writes its CHOICE files assuming that decision is settled toward removal.

- **The runtime side of bundle loading.** That's `02-binary-size-and-cold-start/` and the `.qbc.zst` format itself. The pipeline produces the file; the runtime consumes it. This epic doesn't touch the consumer.

- **Plugin compilation.** Plugins are `cargo build` or `zig build` invocations driven by the CLI (`01-cli/plugin-subcommands.md`). The pipeline doesn't compile plugins; it consumes their `.d.ts` files generated by `carbon plugin sync`.

- **Cross-compilation of the kernel.** Pure CLI/distribution territory (`09-distribution-and-updater/cross-compilation.md`).

- **Worker pool sizing in production.** This epic is about the build pipeline's worker pool (per-file Babel + Bun.build instances). The runtime's worker pool (UI thread vs engine thread) is a different system in `08-framework-layer/`.

## Reading order

If you want to make any decision in this epic, start with `babel-future.md`, because every other file's effort estimate depends on what Babel becomes. Then read `bundler-choice.md` (which is shorter because the answer turns out to be cleaner than it looks). Then drill into the feature briefs in any order — they don't depend on each other.

If you're focused on the dev-loop user experience, read `build-cache.md` first (the 240× warm-rebuild win), then `reactive-hmr.md` (the state-preserving save), then `incremental-graph.md` (the signature-based invalidation that makes the cache hit on most edits).

If you're focused on the production-build user experience, read `asset-pipeline.md` and `type-generation.md`. Both are smaller-scope but ship with v1.0.

## Latency targets

The numbers below are the v1.0 commitments. They are not where the pipeline is today.

| Phase | Cold (first run) | Warm (cache hit) |
|---|---|---|
| File-watch debounce | n/a | 50 ms |
| DSL pass (per file) | 5–15 ms | ~50 µs (cache lookup) |
| Bun.build transformer (TS strip + JSX desugar + downlevel) | 5–10 ms per file | covered by cache |
| Bundle composition + tree-shake | 200–500 ms (200-file project) | 5–10 ms (only changed files re-emit) |
| Sourcemap composition | 50–150 ms (200-file project) | 1–2 ms |
| QuickJS bytecode + LZ4 | 100–300 ms | 100–300 ms (no cache benefit; cheap enough) |
| **Total cold (200 files, 8 cores)** | **~3–5 s** | n/a |
| **Total warm (no source changes)** | n/a | **~10 ms** |
| **Total warm (one file edited)** | n/a | **~50 ms** |

The cold-build target (~3–5 s on 8 cores for 200 files) is achievable today with the work in `babel-future.md` (drop preset-env + preset-typescript) and `incremental-graph.md` (parallelise across workers). The warm-build target (~10 ms) is achievable with `build-cache.md` plus the parallel pool keeping a warm Babel + Bun.build state between rebuilds (Pattern B in `01-cli/build-pipeline-integration.md`'s long-lived pipeline process).

The warm-edit target (~50 ms) is the same machinery plus signature-based invalidation. The end-to-end save-to-pixel target (~250 ms) needs the kernel's reload latency on top, which is mostly bundle eval cost (~150–200 ms today) — `reactive-hmr.md` brings this to ~80 ms by reusing the JS realm and only re-evaluating changed module bodies.

## Status snapshot

- **Pipeline today:** Bun.build + Babel (preset-typescript + preset-solid + preset-env + DSL plugin) + bytecode + LZ4. Single-threaded per file; no cache; no incremental graph; full-bundle HMR with state loss.
- **Cold build:** 8–16 s on a 200-file project.
- **Warm build:** same as cold (no cache).
- **HMR:** ~200 ms full bundle reload with all signals reset.
- **Sourcemaps:** composed via `mozilla/source-map` (slow; 10× slower than `@parcel/source-map`). Mostly correct on edge cases; not property-tested.
- **Asset pipeline:** working, hashed via SHA-256 (should be BLAKE3), no 16 MB cap, no dedup verification.
- **Type generation:** does not exist. Plugin commands are typed by hand-written `.d.ts` files that drift from `plugin.toml`.
- **Build cache:** does not exist.
- **Worker pool:** does not exist (single-threaded).
- **Reactive HMR:** does not exist (full bundle reload only).

The biggest single gap is the build cache. Shipping it is one focused person-week of work, and it returns 240× warm-rebuild speedup on the day it lands. Every other piece in this epic is downstream of that — once warm rebuild is ~10 ms, the next bottleneck is the kernel's bundle re-eval, which is what `reactive-hmr.md` addresses.

## Guardrails specific to this epic

- **G-build-1.** No textual preprocessing of source files. After `06-dsl/textual-preprocessor.md` removes the current preprocessor, every pass operates on a real AST. New DSL constructs that need preprocessing get rejected.
- **G-build-2.** The build pipeline never silently fetches anything from the network. Plugin types come from local `plugin.toml` files; assets come from the project tree; cache lives in `.carbon/cache/`. No CDN, no registry calls during a normal `dev` or `build`.
- **G-build-3.** The cache key includes every input that affects output. Forgetting an input means stale cache hits, which means wrong bytes in production. Every cache-key field is documented and tested.
- **G-build-4.** Sourcemaps are composed at pipeline end, not pairwise. Composition through `@parcel/source-map` (or equivalent Rust-backed library). Property test in CI.
- **G-build-5.** No pass produces text without producing a sourcemap. An identity pass that drops the map silently is the worst kind of bug — every editor `Go to Definition` and stack trace breaks downstream.
- **G-build-6.** The pipeline is deterministic. Same inputs produce same outputs, byte-for-byte. Reproducible builds depend on this. Random ordering of file enumeration, non-deterministic hash seeds, and timestamp-tainted output are all banned.
- **G-build-7.** The capability lockfile is derived, not hand-written. `@needs` annotations are the source of truth; `carbon.permissions.lock` is the artifact. CI fails if the artifact diverges from a fresh derivation.

## What v1.0 success looks like

A developer runs `carbon dev`. The cold build finishes in under 5 seconds on their 8-core laptop. They edit a component's render function. Within 250 ms of save, the change appears in the running window with their scroll position, expanded sidebar, and form contents preserved. They edit a different component to add an export. Within 250 ms, the change appears, plus the consumers of that export rebuild silently in the background. They typo `asset("./logoo.png")`; within 50 ms they see a structured error in the terminal pointing at the source line with a remediation hint. They run `carbon build` for a release; the output is a single deterministic `.qbc.zst` file plus an `.assets.json` manifest plus a derived `carbon.permissions.lock`, all reproducible byte-for-byte across machines.

That experience is what every file in this epic is in service of. The current pipeline gets perhaps 30% of the way there. The work is plannable, mostly low-risk, and frontloaded onto two or three high-leverage features (the build cache, the worker pool, and reactive HMR).

## Open sub-questions

These are open at the epic level; the per-file briefs and CHOICE documents drill into them.

1. **What's the resting place for Babel?** Drop entirely once the DSL is on `swc_core` (option in `babel-future.md`)? Keep as a 200-line module that runs only the DSL visitors? Keep as the "community plugin" sidecar after the first-party DSL pass goes Rust? The decision shapes effort estimates for the next 12 months.
2. **Does the pipeline ship as a single long-running process or one-per-build?** Long-lived for `dev` (so workers stay warm); fresh for `build` and `bundle` (where the spawn cost amortises over wall-time). This is `01-cli/build-pipeline-integration.md`'s Pattern B question; the pipeline-side answer follows from there.
3. **How is the cache shared across teammates?** A Bazel-style content-addressed remote (via S3 or R2) is attractive in monorepo contexts and overkill solo. Defer until v1.1, but design the cache-key format to be portable now.
4. **What's the cache eviction policy?** Time-based (delete entries older than 14 days) plus size cap (default 1 GB). Both knobs configurable in `carbon.toml`. Not load-bearing for v1; needs a sensible default.
5. **How does the pipeline express progress to the CLI?** Event-based protocol per `01-cli/build-pipeline-integration.md` — `phase_start`, `file_built`, `warning`, `error`, `bundle_ready`. The pipeline emits; the CLI renders. This is more "wire format" than "pipeline" but lives at the seam.

These can wait on the CHOICE files settling. The bias is to ship the build cache first, because every other piece compounds with a working cache, and the cache is a strict superset improvement that survives any later refactor.

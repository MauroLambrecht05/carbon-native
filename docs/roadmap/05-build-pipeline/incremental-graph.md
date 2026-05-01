# Incremental graph and worker pool

The build cache (`build-cache.md`) makes warm rebuilds fast on the typical "no-source-changes-since-last-build" path — 10 ms for a 200-file project. The cache also makes the typical *single-file edit* fast — around 50 ms — because 199 of 200 files hit the cache and one file goes through the DSL pass cold.

This file is about what happens when an edit *does* propagate. If the user adds a new export to `Button.tsx`, every file that imports `Button` may need to rebuild because their bundled output references the new shape. If they remove an export, importers fail. If they edit only the body of a function (no signature change), no importer needs to rebuild.

Distinguishing those three cases — body change, surface change, dependency change — is the job of the **incremental graph**. The graph plus the cache plus a worker pool is what gets cold builds under 5 seconds and warm rebuilds under 50 ms reliably across edit shapes.

This file describes the worker pool, the graph, and how they combine to make the common edit feel instant.

## The shape of the problem

Today's pipeline is single-threaded per file and rebuilds the entire bundle on any change. Two problems:

1. **Single-threaded.** Per-file Babel runs at 40–80 ms. On 200 files, that's 8–16 s wall-clock. Modern dev laptops have 8–16 cores; we're using one of them. Six to fifteen are idle while the developer waits.
2. **No graph.** When `Button.tsx` changes, we don't know whether to also rebuild `Form.tsx` (which imports `Button`). The safe answer is "rebuild everything." The right answer is "rebuild only Form.tsx if Button.tsx's exports changed."

The first problem is a worker pool. The second is a dependency graph with signature-based invalidation. Together they take warm rebuilds from 8–16 seconds to under 50 milliseconds in the common case.

## Worker pool

The pool sits inside the build pipeline process (per `01-cli/build-pipeline-integration.md` Pattern A or the long-lived Bun sidecar in Pattern B). It's sized at `availableParallelism() - 1`, leaving one core for the orchestrator (the cache coordinator, the file watcher, the bundler).

Each worker holds:

- A warm Babel runtime (~30 MB resident, with the DSL plugin's JIT-compiled visitors).
- A warm Bun.build transformer instance (~15 MB resident).
- A reference to the in-memory cache layer (or its own slice of it; see below).

The "warm" part matters. Importing Babel and instantiating its plugin chain takes about 50 ms cold. Doing this once per worker at pool startup, then keeping the runtime alive across rebuilds, means per-task overhead is around 0.3 ms (the cost of a Bun worker IPC dispatch).

Tasks are distributed at file-level granularity. Each worker takes one file at a time, runs cache lookup → DSL pass → write back to cache, returns the result. Files are dispatched round-robin or via a work-stealing queue (the JS-ecosystem standard library `piscina` or `tinypool` provides this; either works; we pick whichever has the smaller dependency footprint).

### Memory budget

Eight workers at ~45 MB each = ~360 MB resident. This is comparable to a Vite dev server's memory and entirely acceptable on a modern dev machine. CI runners with constrained memory can configure the pool size:

```toml
[build.workers]
count = 4              # default: availableParallelism() - 1
max_memory_mb = 512    # eviction threshold per worker before recycle
```

When a worker exceeds its memory cap (rare; happens with degenerate input files, possibly a 50 MB JSON import), it's recycled — torn down and a fresh worker spawned. The pool quiesces tasks routed to that worker during recycle, which adds ~50 ms of latency to those tasks but doesn't propagate.

### Per-worker cache slicing

Two designs for the cache layer:

- **Shared cache across workers.** Every worker reads/writes the same in-memory cache. Requires a mutex on the cache map (cheap; reads vastly outweigh writes; contention is low).
- **Sliced cache per worker.** Each worker has its own slice of the cache, partitioned by hash prefix. No mutex; perfect parallelism on reads and writes.

We pick **shared cache with a `parking_lot::RwLock`** (the JS equivalent on the orchestrator side; on the Bun side it's a single shared `Map` since Bun workers share memory through `SharedArrayBuffer` for typed arrays only). The shared design is simpler, the contention is low (writes are 1% of operations and they're fast), and a sliced design wastes RAM by duplicating hot entries across slices.

### Parallelism scaling

Theoretical scaling on 8 cores at 200 files:

- Single-threaded baseline: 200 × 40 ms = 8 s.
- Perfect 8-way parallelism: 200 × 40 ms ÷ 8 = 1 s.
- Realistic 8-way parallelism: ~1.5 s (worker dispatch overhead, GC pauses on the orchestrator, sourcemap merge on the main thread, straggler files that take 200+ ms to process).

So roughly 5–6× speedup on 8 cores for cold build. Not the perfect 8× because of straggler files and the inevitable serial work (sourcemap composition, bundle assembly).

For warm rebuilds (single file edited), parallelism doesn't help — there's only one file to do real work on. The worker pool's value there is keeping the cache hot across the 199 cache hits, which is around 10 ms total either way.

The combined-effect numbers, with cache + worker pool + Option A from `babel-future.md` landed:

| Workload | Today | After this work |
|---|---|---|
| Cold build, 50 files, 8 cores | 2–4 s | 0.4–0.7 s |
| Cold build, 200 files, 8 cores | 8–16 s | 1.5–2.5 s |
| Cold build, 500 files, 8 cores | 20–40 s | 3.5–6 s |
| Warm rebuild, no source changes | 8–16 s | ~10 ms |
| Edit-one-file warm | 8–16 s | ~30–50 ms |

The cold-build column is the worker pool's contribution. The warm-rebuild column is the cache's contribution. Together they're the dev-loop pitch: **your cold build is 5× faster, your warm build is 1000× faster, and your typical edit-and-save is 200× faster.** The end-to-end save-to-pixel target of <250 ms (`01-cli/dev-loop.md`) is achievable.

## The module dependency graph

The graph tracks, for each module, what it imports, what it exports, and a hash of its public surface. Maintained per-build, persisted to disk, rehydrated on startup.

### Node shape

```rust
struct ModuleNode {
    path: PathBuf,
    content_hash: BlakeHash,            // BLAKE3 of source bytes
    output_hash: BlakeHash,             // BLAKE3 of post-DSL-pass output
    imports: Vec<ModuleId>,             // forward deps: what this imports
    importers: Vec<ModuleId>,           // reverse deps: who imports this (derived)
    exports_signature: BlakeHash,       // hash of public surface
    metadata: ModuleMetadata,           // assets, capabilities, workers
}

struct ModuleMetadata {
    assets: Vec<AssetHash>,
    capabilities: Vec<CapabilityRef>,
    workers: Vec<WorkerSpec>,
    module_kind: ModuleKind,            // Source | Asset | StyleSheet | etc.
}
```

The `exports_signature` is the load-bearing field. It hashes the names of named exports plus their TypeScript type shapes (when the consumer cares about types — for runtime-only TS strip, only names matter; for declaration emission, types matter too).

### Signature-based invalidation

When a file changes, we recompute its `content_hash` from new source. If unchanged (the editor saved without real changes — a common pattern), we skip the rest. If changed, we run the DSL pass on the new source and compute the new `output_hash`, `exports_signature`, and `metadata`.

Then we compare the new signature to the old:

- **Same signature.** The public surface didn't change. Only the changed file rebuilds. Importers keep their cached output. This covers the most common edit shape — adjust a function's body, tweak a JSX literal, fix a logic bug.
- **Different signature.** The public surface changed. Walk the transitive closure of importers and rebuild each. This covers the less-common but still-important shape — add an export, rename an export, change a type.

In pseudocode:

```
on_file_change(path):
    let m = graph.get_or_load(path)
    let new_content_hash = blake3(read(path))

    if new_content_hash == m.content_hash:
        return                              // no real change; skip

    let (new_output, new_metadata) = compile(path)
    let new_export_sig = hash_signature(new_metadata.exports)

    let dirty = HashSet::from([path])

    if new_export_sig != m.exports_signature:
        // Public surface changed: rebuild transitive importers.
        let mut frontier = m.importers.clone()
        while let Some(id) = frontier.pop() {
            if dirty.insert(id) {
                frontier.extend(graph[id].importers.clone())
            }
        }

    m.content_hash = new_content_hash
    m.exports_signature = new_export_sig
    m.output_hash = blake3(&new_output)

    for d in dirty {
        if d != path { recompile(d) }
    }
    notify_bundler(dirty)
```

The transitive-importer walk terminates quickly in practice. A typical TSX project has ~3 levels of import nesting; even on a worst-case hub-shaped module (everyone imports `theme.ts`), the rebuild is bounded by the project's file count and most of the rebuilds hit the cache because the changed file's signature didn't reach them.

### What gets included in `exports_signature`

The signature covers:

- Names of named exports.
- Default-export presence (boolean: "has default" or "doesn't").
- For TypeScript: the public type shape of each export (only if downstream consumers depend on types — for pure runtime build, this is irrelevant; for `.d.ts` emission, it matters).
- `asset(...)` calls (their hashes) — a changed asset hash means consumers see a different `__asset(...)` value, so importers rebuild.
- `using` declarations that affect the module's interface (rare; the DSL pass marks them).
- Re-exports (`export * from "./foo"`). Re-exports propagate signature changes from the upstream module.

What's **not** in the signature:

- Function bodies. The whole point: changing a body should not invalidate importers.
- Comments, whitespace, imports of internal modules. None of those affect the public surface.
- Internal const declarations (not exported). Same.

The implementation walks the post-DSL-pass AST once and hashes the relevant nodes. Cost: ~100 µs per file, included in the per-file processing cost.

### DSL-specific edges

Carbon's DSL adds first-class graph edges that aren't ESM imports:

- `asset("./logo.png")` is an edge from the module to the asset file. A change to `logo.png` triggers rebuild of the importing module (because the hash changes, so the lowered `__asset("...")` call changes).
- `using SomeModule` is an edge to a module providing a scope. Treated as a regular import for graph purposes.
- `@needs(Capability)` is metadata, not an edge — the capability is collected into the lockfile but doesn't connect modules.

The DSL pass's metadata (`metadata.assets`, `metadata.workers`, etc.) feeds directly into the graph at the `ModuleMetadata` level. The graph builder reads it; no additional walk needed.

### Persistence

The graph is persisted to `.carbon/cache/graph.bin` at clean shutdown of `carbon dev`:

```
[magic: u32 = 0xC4B0_6A4F]    // CarbonGraf
[version: u32]
[node_count: u32]
[for each node: serialize ModuleNode]
[crc32: u32]
```

Bincode-encoded, ~200–500 bytes per node. A 200-file project's graph is around 40–100 KB. Trivial to write at shutdown, trivial to load at startup.

On dirty shutdown (Ctrl-C, crash, OOM), the graph file may be stale. On startup we **validate by re-hashing source files** and comparing to the recorded `content_hash`. Re-hashing 200 files at ~3 GB/s/core (BLAKE3's throughput) is well under a second. Files that mismatch get queued for rebuild; files that match keep their graph node.

The reason for re-hash on startup rather than trusting `mtime`: `mtime` lies (timezones, copy-from-backup, NFS clock skew, `git checkout` resetting mtimes). Content hash never lies.

For really cold startups (no graph file at all, first `carbon dev` on a project), we build the graph in the first cold build pass. This is part of the cold-build wall-time; it doesn't add overhead to the warm path.

## Sourcemap composition

Every pass that produces text from text must emit a sourcemap that maps text-out → text-in. The chain of passes is:

```
TSX  →  [Bun.build transformer: TS strip + JSX desugar]  →  TSX'  →  [DSL pass]  →  TSX''  →  [Bun.build bundler]  →  JS  →  [bytecode]  →  .qbc.zst
```

Each arrow generates a sourcemap. The final composition needs to map a byte offset in the bundled JS back to a (file, line, column) in the original TSX. Five mappings: TSX → TSX' (transformer), TSX' → TSX'' (DSL), TSX'' → JS (bundler), JS → bytecode (QuickJS qjsc), bytecode → bundle (LZ4 framing — not a real source mapping, just a byte offset adjustment).

### Composition library

We use **`@parcel/source-map`**, which is Rust-backed (via napi-rs) and around 10× faster than `mozilla/source-map`. The composition is `O(mappings)` and runs in single-digit milliseconds per file. For a 200-file project, total composition time is around 50–150 ms — meaningful in cold builds but invisible in warm rebuilds (where most files hit the cache and re-use cached sourcemaps).

`@parcel/source-map`'s API is straightforward:

```ts
const map = new SourceMap();
map.addRawMappings(transformerMap);
map.extends(dslMap);          // composes: this map maps from TSX' to TSX, the upstream maps TSX' to TSX''
map.extends(bundlerMap);
const finalMap = map.toBuffer();
```

### Pitfalls

The triage analysis (`carbon-ideas/production/babel-and-modules/03-babel-incrementality.md`) flags several:

1. **Identity passes that drop maps.** A formatter or linter that "passes through" code but emits no map silently breaks the chain. **Every pass must emit a map, even if it's an identity map.** This is enforced via guardrail G-build-5.
2. **Range vs point mappings.** Babel emits point mappings; some passes emit range mappings; mixing requires care. The DSL pass and Bun.build's transformer both emit point mappings; we standardise on point.
3. **Names table.** Maps carry an optional `names` array used by debuggers. Composition merges these correctly only if both inputs declare them. The DSL pass populates names where it can; we accept blanks where it can't.
4. **Inline vs external.** Inline maps are convenient in dev (one fewer file to manage); external maps are needed for prod tooling. Carbon emits external in dev (faster — no base64 inflate) and external in prod with the map uploaded to a symbol server.
5. **`sources` rebasing.** When composing across passes that were authored at different paths (rare in carbon-native; possible in monorepos), the `sources` array gets relative paths from different roots. Normalise to absolute paths before composing.

### Property test

A property test in CI: pick a random byte offset in the final bundled JS, walk the composed sourcemap, assert the resulting (file, line, column) corresponds to a real character in the original source. Easy to write, catches whole categories of regression. Run it on the kitchen-sink demo and a few snapshot fixtures every CI run.

## Watch-mode lifecycle

The CLI's file watcher (`01-cli/dev-loop.md`) emits change events. The pipeline consumes them:

1. Watcher event arrives. Debounced 50 ms (avoid editor atomic-save bursts).
2. The CLI hands the changed file paths to the pipeline.
3. The pipeline runs the on-change algorithm above for each path:
   - Re-read source.
   - Compute content hash; if unchanged, skip.
   - Run DSL pass (cache miss → fresh compile; cache hit → reuse).
   - Compare exports_signature; walk importers if changed.
   - Mark dirty set.
4. The bundler is asked to re-bundle with the dirty set. Bun.build's incremental hooks (or our own diffing) produce the new bundle without rebuilding unchanged modules.
5. Bytecode + LZ4 over the new bundle.
6. The CLI signals the kernel for HMR or full reload.

The "ask the bundler to re-bundle" step is where the 200 ms warm-rebuild target gets tested. If the bundler always does a full rebundle, we eat the bundler's cost on every edit (~200–500 ms on Bun.build for 200 files cold). With incremental bundling (only the changed module's output is replaced; the rest of the chunk is reused), the cost drops to single digits of milliseconds.

Bun.build doesn't natively expose incremental bundling as cleanly as esbuild's `incremental: true`. For v0.5 we run Bun.build over the full module set on every edit and rely on its internal caching to skip unchanged files. For v1.0 we may switch to esbuild specifically because of its incremental API (this is the swap option in `bundler-choice.md`), or implement a thin module-replacement layer over Bun.build.

### Multi-file edits (find-and-replace)

If the user does `git checkout` or a multi-file find-and-replace, all changed files appear simultaneously. The watcher batches events with a 50 ms debounce. The rebuild treats the batch as one round of dirty propagation — important because otherwise importers may be rebuilt against a partially-updated dep set.

The on-change algorithm runs over the entire batch before any importer-walk happens. All files in the batch get their new `content_hash` and `exports_signature`; then importers are walked once across the merged dirty set.

### Watcher restart

If the watcher itself crashes (rare; `notify-rs` and `chokidar` are both stable), the dev loop catches the error, prints "watcher restarted; save again to resync," and re-initialises. The user might miss one save's worth of changes; the next save re-syncs.

## What `incremental` does NOT cover

- **Full TypeScript type-check.** We don't run `tsc` incrementally. Type errors are reported by the editor's tsserver (and by `tsc` in CI). The build pipeline strips types with Bun.build's transformer; it doesn't validate them. (`carbon-ideas/features/architecture/09-dsl-and-build-pipeline.md` D-085 discusses this.)
- **Cross-language incrementality.** A change to a Rust plugin (`./plugins/foo/src/lib.rs`) doesn't trigger pipeline incremental work directly. Plugin builds are out-of-process `cargo build` invocations driven by the CLI; they ship `.dll`/`.so` files independently. The pipeline doesn't see Rust source.
- **Asset transformation incrementality.** An image change re-hashes; the importers see a new asset hash and rebuild. We don't do any decode/transform of images at build time (other than format-sniffing); asset bytes flow into the bundle as-is. The "incremental" of assets is just "re-emit the asset bundle entry."
- **Bundle-level incrementality across `dev` invocations.** When `carbon dev` exits and restarts, the cache and graph are persisted; the bundle is rebuilt cold on first run. The bundle itself is not cached because rebundling from cached per-file outputs is cheap (~200–500 ms).

## Memory budget

The pipeline's memory budget during a long-running `dev` session:

- 8 worker processes × 45 MB resident = 360 MB (the largest line item).
- In-memory cache: 256 MB cap, configurable.
- Module graph in memory: 40–100 KB for a typical project; nothing.
- Watcher state: a few hundred KB.
- Sourcemap composition buffers: transient; freed per-build.

Total during steady-state `dev`: around 600 MB. A bit higher than a Vite dev server's typical resident set (~400 MB). Acceptable on an 8-core 16 GB dev laptop; configurable down for memory-constrained CI.

## Failure modes

- **Worker crash.** Detect; recycle; reroute pending tasks. The user sees a "worker recycled" message; build continues. If the same task crashes 3 times in 60 seconds, the pool quarantines the worker class (probably a degenerate input file) and falls back to single-threaded for the affected task.
- **Cache corruption.** Per-entry CRC catches it. Treated as miss; recompute. Caching restores on the next write.
- **Graph corruption.** Graph file CRC catches it. Discard graph; rebuild from scratch on next cold build (one-time cost).
- **Sourcemap composition error.** Treated as a build error; print warning ("sourcemap may be incorrect"); continue (the build itself isn't blocked, just the sourcemap is suspect). Property test catches regressions in CI.
- **Pipeline OOM.** Worker recycles trim memory pressure; full pipeline OOM is an edge case. The CLI catches the SIGKILL/OOM signal and restarts the pipeline process; the dev session continues with a "pipeline restarted" message.
- **File-watch event lost.** `notify-rs` and `chokidar` both have known edge cases (network filesystems, symlink farms). When detected, the watcher debouncing window doubles temporarily. If the user complains the change isn't picked up, "save twice" is the workaround; not pretty but rare.

## Realistic implementation effort

- Worker pool integration: ~3 dev-days (using `piscina` or `tinypool`).
- Module graph (in-memory): ~1 dev-week.
- Graph persistence + rehydration: ~3 dev-days.
- Signature-based invalidation: ~3 dev-days.
- Sourcemap composition via `@parcel/source-map`: ~3 dev-days.
- Property tests for sourcemap fidelity: ~2 dev-days.
- Property tests for invalidation correctness: ~2 dev-days.
- Watch-mode integration with the CLI: ~3 dev-days.
- Documentation and examples: ~2 dev-days.

**Total: ~5 dev-weeks** for the full incremental + parallel + sourcemap stack. Ships in v1.0 (the cache from `build-cache.md` ships first in v0.5; this builds on top).

## What ships when

- **v0.5**: build cache + filesystem-sharded layout + property tests. (Per `build-cache.md`.)
- **v0.5**: worker pool with file-level dispatch. Cold-build parallelism wins land here.
- **v1.0**: module graph with signature-based invalidation. Edit-one-file warm-rebuild target hits.
- **v1.0**: `@parcel/source-map` composition with property tests. Sourcemap fidelity guarantees land.
- **v1.0**: graph persistence and rehydration. Cold-startup time on a warmed cache improves.
- **v1.x**: stale-while-revalidate mode for ultra-fast perceived rebuilds (ship cached output immediately, rebuild in background, swap when ready). Cuts perceived warm-rebuild latency to ~5 ms at the cost of one frame of stale output.

## Open sub-questions

1. **Worker count on memory-constrained CI.** Default is `availableParallelism() - 1`. CI runners with 4 GB of RAM and 8 cores hit memory pressure with 7 workers × 45 MB. Provide a `CARBON_BUILD_WORKERS=2` env var; default scales with detected memory.
2. **Should the graph be exposed to user plugins?** An immutable read-only view is safe and useful (a plugin could query "who imports me?"). A mutable view is a footgun. Probably yes for read-only; never for mutable. Defer until plugin authoring story for build extensions matures (post-v1).
3. **Stale-while-revalidate semantics.** Mentioned above. The trade-off is "user sees old output for one frame after save, then the new output a few ms later" vs "user waits for the rebuild to finish." Most users prefer the former. The HMR layer (`reactive-hmr.md`) needs to handle the swap correctly.
4. **Per-worker capability.** Today every worker is identical. Could specialise — one worker handles only DSL passes, another handles only sourcemap composition, etc. Adds complexity for small wins; skip unless profiling shows specialisation pays off.
5. **Cross-process pipeline (each file in its own subprocess).** Robustness win (a crash in one file doesn't take down the pool) at the cost of significant per-file IPC overhead (~5 ms vs ~0.3 ms intra-process). Not v1; revisit if pipeline robustness becomes an issue.
6. **Distributed builds.** Sharing the cache across teammates (Bazel-style remote cache, see `build-cache.md`'s open questions) opens the door to distributed compilation — one developer's compile of `Button.tsx` warms another's cache. Highly attractive for monorepo and team setups; v1.5+.
7. **Bundle-level incremental in Bun.build.** Bun.build's incremental support is evolving. If it doesn't catch up by v1.0, we either swap bundlers (per `bundler-choice.md`) or implement a thin module-replacement layer.

These are tractable. The v0.5 + v1.0 ship covers the user-visible wins; the rest is optimisation on top.

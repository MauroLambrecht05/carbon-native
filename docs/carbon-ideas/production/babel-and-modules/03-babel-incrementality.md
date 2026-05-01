# 03 — Parallelism, Source Maps, Watch-Mode Incrementality

## Problem

Once caching and hybrid pipeline land, the next bottlenecks are: making cold builds use all CPU cores, keeping source-map fidelity across multiple passes, and ensuring watch-mode rebuilds touch only what's changed plus its reverse dependencies.

## 6. Parallelism

Babel is single-threaded per file. Plugin chains do not parallelize visitors — they merge them into one walk. So per-file parallelism is not available, but **across-file parallelism is**.

### Realistic speedup

Carbon's typical project (50–500 files) on an 8-core CPU:

| Files | Single-threaded Babel | 8-way parallel | Speedup |
|---|---|---|---|
| 50 | 2–4 s | 0.4–0.7 s | ~5–6× |
| 200 | 8–16 s | 1.5–2.5 s | ~6–7× |
| 500 | 20–40 s | 3.5–6 s | ~6–7× |

Why not 8× on 8 cores: GC pauses on the orchestrator process, cold-start cost of worker threads, sourcemap merging on the main thread, and inevitable straggler files (the 600-LOC monster).

SWC parallelizes inside its own bundler (`swc_bundler`); when used as a transformer per file, parallelism is the host's job. Rspack, Vite-with-SWC, and Carbon all need to spin up a worker pool.

### Implementation in Carbon's Node host

- Use `node:worker_threads` with a pool (`piscina` is the standard choice; `tinypool` is what Vitest uses, slightly lighter).
- Pool size: `os.availableParallelism() - 1` (leave a core for the orchestrator).
- Each worker holds a warm Babel + SWC instance — DO NOT re-import per task; the import cost is ~50 ms.
- Distribute by file, not by chunk. File-level granularity is coarse enough to amortize task-dispatch (~0.3 ms with `piscina`).
- For the eventual native Rust plugin: parallelism inside the plugin via Rayon. Free.

### Memory cost

Each worker holds a Babel runtime (~30 MB) and an SWC runtime (~15 MB). Eight workers ≈ 360 MB resident. Acceptable on dev machines; configurable for CI containers.

## 7. Source-map fidelity across multiple passes

The silent killer. Each pass that produces text from text must also produce a sourcemap that maps text-out → text-in. The chain is composed left-to-right.

### Composition mechanics

Two passes:

```
A.tsx  --(Pass1)-->  A.dsl-lowered.tsx + map1   (map1: lowered -> original)
                          |
                          v
                     --(Pass2)-->  A.js + map2  (map2: js -> lowered)
```

Final map (`js -> original`) is the composition `map1 ∘ map2`. The `mozilla/source-map` package ships `SourceMapGenerator.applySourceMap` which does exactly this. `@parcel/source-map` (Rust-backed via napi-rs) is ~10× faster and recommended for the host.

### Pitfalls

1. **Identity passes that drop maps.** A formatter or linter that "passes through" code but emits no map silently breaks the chain. Every pass *must* emit a map, even if it's an identity map.
2. **Range vs point mappings.** Babel emits point mappings; some passes emit range mappings; mixing requires care. Stick to point mappings.
3. **Names table.** Maps carry an optional `names` array used by debuggers to display original identifier names. Composition must merge these correctly; `applySourceMap` does this but only if both inputs declare them.
4. **Inline vs external.** Inline maps (`//# sourceMappingURL=data:...`) are convenient in dev; external maps (`*.js.map` sibling) are needed for prod tooling. Carbon should emit external in dev (faster — no base64 inflate) and configurable in prod.
5. **`sources` rebasing.** When composing across passes that live in different working directories (rare in Carbon, common in monorepos), the `sources` array gets relative paths from different roots. Normalize to absolute or to a single root before composing.

### Strategy

- Standardize on `@parcel/source-map`'s `SourceMap` type as the in-memory representation across all passes.
- One composition step at pipeline end, not pairwise (less rounding error).
- A property test in CI: pick a random byte offset in the final JS, traverse the chain, and assert the resulting (file, line, col) corresponds to a real character in the original source. Easy to write, catches whole categories of regression.

## 8. Watch-mode incrementality

The dependency graph determines what to rebuild on a file change. Today Carbon (presumably) rebuilds touched files; correct incrementality also rebuilds *reverse dependencies* of touched modules whose public surface changed.

### The graph

Nodes: modules (resolved file paths). Edges: `import` / `using` / `asset` references. Maintained per-build, persisted in `.carbon/cache/graph.bin`.

### Pseudocode

```
struct ModuleNode {
  path: PathBuf,
  content_hash: Hash,         // blake3 of source
  output_hash: Hash,          // blake3 of compiled output (the cache value's hash)
  imports: Vec<ModuleId>,     // forward deps (what this imports)
  importers: Vec<ModuleId>,   // reverse deps (who imports this) - derived
  exports_signature: Hash,    // hash of public surface (named exports, types if exposed)
}

fn on_file_change(path):
    let m = graph.get_or_load(path)
    let new_content_hash = blake3(read(path))
    if new_content_hash == m.content_hash:
        return  // touch with no real change (editor save quirk); skip

    let (new_output, new_metadata) = compile(path)
    let new_export_sig = hash_signature(new_metadata.exports)

    let dirty = HashSet::from([path])

    if new_export_sig != m.exports_signature:
        // Public surface changed: rebuild everyone who imports us.
        let mut frontier = m.importers.clone()
        while let Some(id) = frontier.pop():
            if dirty.insert(id):
                frontier.extend(graph[id].importers.clone())
        // (transitive closure of importers)

    m.content_hash = new_content_hash
    m.exports_signature = new_export_sig
    m.output_hash = blake3(new_output)

    for d in dirty:
        if d != path: recompile(d)
    notify_bundler(dirty)
```

### Key idea: signature-based invalidation

If you edit the *body* of a function but not its signature, *only that file* needs recompilation; importers can keep their cached output. This is exactly how Turbopack and Vite's incremental graph work, and why they feel instant on most edits.

The `exports_signature` hash should cover:
- Names of named exports.
- Default-export presence.
- For TS, the public type signature (only if downstream consumers depend on types — for runtime-only TS strip this is irrelevant; for declaration emission it matters).
- `asset` and `using` declarations that affect the module's interface.

### Asset and DSL-specific edges

Carbon's DSL has `asset "foo.png"` and `using SomeModule` and `@needs Capability`. These are first-class graph edges in addition to JS imports. The graph builder must extract them during the DSL pass and write them to `metadata.assets` / `metadata.imports` / `metadata.capabilities` on the cache entry.

A change to `foo.png` triggers rebuild of importers of the asset — *not* of every file, *not* of nothing.

### Persistence

Persist the graph to disk on a `carbon dev` clean shutdown; rehydrate on startup. On dirty shutdown (Ctrl-C, crash), validate by re-hashing source files and comparing — fast (`blake3` is ~3 GB/s/core). A 500-file project rehashes in well under a second.

### Cross-file edits

If the user does a multi-file find-and-replace, all changed files appear simultaneously. The watcher (chokidar / `notify` / Tauri's native watcher) batches events with a debounce (~50 ms). The rebuild treats the batch as one round of dirty propagation — important because otherwise importers may be rebuilt against a partially-updated dep set.

## Recommended direction

- **v1.0:** worker pool with `piscina`; `@parcel/source-map` for composition; signature-based incremental graph.
- **v2.0:** Rayon-parallel native Rust plugin; the same graph machinery applies one tier down.

## Open questions

- Do we want a "stale-while-revalidate" mode where the bundler ships the cached output immediately and asynchronously rebuilds in the background? Cuts perceived latency to zero on warm edits; complicates HMR semantics.
- How much of the graph should be exposed to user plugins? An immutable read-only view is safe and useful; a mutable view is a footgun.

## Effort sizing

Worker pool: 3 dev-days. Source-map composition + property tests: 1 dev-week. Incremental graph: 2 dev-weeks. Persistence + watcher integration: 1 dev-week. Total: ~5 dev-weeks for the full incrementality stack.

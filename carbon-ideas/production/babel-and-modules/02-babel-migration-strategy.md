# 02 — Babel Migration Strategy: Hybrid Pipeline, Native Rust Plugin, Caching

## Problem

Carbon cannot stop the world to rewrite the DSL. The migration must be incremental, must preserve correctness (snapshot-tested DSL output), and must deliver visible speedups at every phase to justify continued investment.

## 3. Hybrid approach — keep Babel for the DSL pass, swap the output pass

The DSL pass is *small surface, complex rewrites*: ~6–10 visitors, each doing semantically rich transformations (signal lowering, draw-block scheduling, asset URL rewriting). This is exactly where Babel's ergonomics shine and where rewriting in Rust is most expensive.

The output pass is *large surface, mechanical rewrites*: TS strip, JSX desugar (already partly the DSL's job — the DSL emits Char-flavored JSX which then needs to become real JS), `import` rewriting, modern-syntax downlevel. This is exactly where SWC eats Babel's lunch.

### Proposed boundary

```
Source TSX
   |
   v
[Pass 1: Babel + @carbon/babel-plugin-dsl]   <-- keep
   |
   v
DSL-lowered TSX (still TS/JSX, but DSL constructs are gone)
   |
   v
[Pass 2: SWC transform + print]              <-- replace Babel
   |
   v
JS + source map
```

Pass 1 outputs a TSX string (and a partial source map). Pass 2 takes that string and produces the final JS. This is two parses — *but Babel's parse + SWC's parse together are still ~3× faster than Babel parse + Babel transform + Babel generate*, because SWC's parse is so much cheaper than Babel's print.

**Even better (advanced):** wire Pass 1 to emit AST directly into SWC via `swc_core`'s `Program` JSON serialization. This is the path Rspack uses to pipe Babel into SWC where unavoidable. It requires AST schema mapping (Babel's ESTree-flavored vs SWC's), and `babel-plugin-transform-to-swc-ast` style adapters exist in the wild but are fragile. Recommend the two-parse approach until the DSL plugin is itself Rust.

### Source-map composition for the boundary

`mozilla/source-map`'s `SourceMapGenerator.applySourceMap` composes Pass 2's map onto Pass 1's. The composition is O(mappings) and runs in single-digit ms for typical files; not a hot spot, but a correctness landmine if forgotten — every editor `Go to Definition` and stack trace depends on it.

## 4. Native-Rust DSL plugin

This is the v2 destination. The DSL visitor set ports to Rust, lives behind a stable Carbon-controlled crate (`carbon-dsl-transform`), and is distributed two ways:

### Distribution options

| Option | How | Pros | Cons |
|---|---|---|---|
| **napi-rs** | `napi build` produces per-platform `.node` binaries; npm `optionalDependencies` selects the right one | Best Node integration; zero startup cost; near-native speed | One artifact per (os, arch, libc) — 6–10 prebuilds; CI matrix expands |
| **WASM** | `wasm32-wasi` build; one artifact for all platforms | Single binary; sandbox; works in browsers | 10–30 % slowdown vs native; WASI feature gaps (threads, fs) |
| **Static binary** | A standalone `carbon-dsl` CLI invoked over stdio | No FFI risk | Process-spawn cost per file; loses streaming; awkward |

**Recommendation:** ship napi-rs prebuilds as primary, WASM as fallback. This mirrors how `@swc/core`, `@parcel/source-map`, `@biomejs/biome`, and `lightningcss` distribute. `napi-rs`'s `@napi-rs/cli` automates the prebuild matrix; their `@node-rs/*` packages are the proof-of-life examples.

### ABI stability

Build atop `swc_core` (currently the most-stable Rust JS-AST crate with a documented version policy) rather than Oxc. SWC bumps `swc_core` major versions roughly every 6–12 months and publishes migration notes. Pin the version aggressively; bump deliberately.

### Effort

A 6-visitor DSL port to Rust on `swc_core` is 6–10 dev-weeks for a stable spec. Add 2 weeks for the prebuild + npm distribution machinery. Add 3 weeks for parity tests against the JS plugin (snapshot tests are mandatory; bit-identical output is not realistic but semantically equivalent output is).

## 5. Caching

Caching is the largest free win in the entire program. It is also the only optimization that survives every future rewrite.

### Cache key

```
key = blake3(
  source_bytes ||
  dsl_plugin_version ||      // semver of @carbon/babel-plugin-dsl
  dsl_spec_version ||        // bumped only when spec changes semantics
  preset_options_hash ||     // user babel.config.js / carbon.config
  rust_toolchain_hash        // for native plugin, irrelevant for JS
)
```

`blake3` over `sha256` because it's ~5× faster and tree-hashable; `@napi-rs/blake-hash` is the npm-side binding.

### Cache value

```
{
  code: string,
  map: SourceMap,
  metadata: { externals: string[], assets: string[], imports: string[] }
}
```

The `metadata` field is what makes incremental builds possible (see `03`).

### Cache placement

Two layers:

1. **Per-module on-disk cache** at `.carbon/cache/dsl/<key[0..2]>/<key>.bin` (sharded by hash prefix to avoid one-directory-with-100k-files filesystem misery on Windows).
2. **In-memory LRU** keyed identically, in the `carbon dev` process, sized by config (default ~256 MB).

Format: a single `bincode`/MessagePack blob per entry (one fs read), not separate `.js` + `.map` files (two fs reads, double the inode pressure).

Storage backend tradeoffs:

- **Filesystem (sharded)** — simple, robust, debuggable. Recommended.
- **SQLite (Bun-style)** — fewer inodes, atomic writes, transactional. Worth it past ~10k modules; overkill below.
- **LMDB** — Bun uses this for some caches; great for read-heavy workloads. Adds a native dep.

### Invalidation

The cache is content-addressed, so invalidation is automatic for source changes. Plugin/spec/config changes invalidate by changing the key prefix — no sweep required; old entries simply become unreachable and get GC'd by an `lru-cache-cleanup` step on `carbon dev` start (delete entries older than 14 days, or above the size cap).

### Where in the pipeline

Cache lookup happens **after** module resolution (so the source path is known) and **before** parsing. On a cache hit, neither parse nor traverse runs — the cached `code` + `map` go straight to Pass 2 (or, if Pass 2 is also cached under a composite key, straight to the bundler). This is the critical move: never re-parse a file you've already transformed.

### Realistic numbers

Cold build: cache empty, every file goes through Babel. Same as today.
Warm build (no source changes): all hits, total DSL pass cost ~= file count × cache lookup (~50 µs each). For 200 files, ~10 ms. **Effectively free.**
Edit one file: 1 miss + 199 hits. Total ~50 ms instead of ~12 s. **~240× speedup.**

This is the bet that makes everything else feel optional.

## Recommended direction

1. Land caching first (1 dev-week). It compounds with every later optimization.
2. Land hybrid pipeline (SWC for output) second (1–2 dev-weeks).
3. Land native Rust DSL plugin in v2.0, distributed via napi-rs + WASM fallback (8–12 dev-weeks).

## Open questions

- Should the cache be shared across teammates via a content-addressed remote (Bazel-style)? Probably overkill for v1, attractive for monorepos at v2.
- Do we cache *partial* pipelines (post-parse, pre-generate)? Probably not — the AST is large and serialization cost approaches re-parsing. Cache only at pipeline boundaries where the artifact is text.

## Effort sizing

Caching: 1 week. Hybrid pipeline: 2 weeks. Rust DSL plugin: 10 weeks. Total v1+v2 program: ~13 weeks of focused work, spread over two minor releases.

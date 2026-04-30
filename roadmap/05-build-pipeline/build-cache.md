# Build cache

The single biggest dev-loop win in the entire roadmap. Today carbon-native has no build cache: every `carbon dev` rebuild reprocesses every file as if it were the first time, even if nothing changed. A 200-file project takes 8–16 seconds cold; a one-character edit takes the same 8–16 seconds because there is no cache to hit. With a content-addressed on-disk cache that stores per-file DSL-pass output, the same 200-file project does the warm rebuild in around **10 milliseconds** — a 240× speedup on the most common operation a developer performs (hitting save).

The cache is also the only optimisation in this epic that survives every later refactor. It compounds with the worker pool, with reactive HMR, with the eventual port of the DSL pass to Rust on `swc_core`. Whatever the pipeline becomes, the cache stays. That's why it ships first and why every other piece in the epic assumes it exists.

This file is the feature brief for the cache: what it is, how it's keyed, what it stores, where it lives, how invalidation works, and what the risks are.

## What the cache stores

The cache is keyed at the DSL-pass boundary — that is, after a file has gone through TypeScript stripping (via Bun.build's transformer or whatever `babel-future.md` settles on) and through the carbon DSL plugin's visitors. The output at this boundary is a TSX-shaped string with the DSL constructs lowered, plus a sourcemap, plus metadata extracted by the visitors.

What gets cached, per file:

```
{
  code: string,           // the post-DSL-pass TSX text
  map: SourceMap,         // composed sourcemap from input to this point
  metadata: {
    externals: string[],         // imports that should be marked external
    assets: string[],            // BLAKE3 hashes of asset() calls in this file
    imports: string[],           // resolved paths of import statements
    exports_signature: string,   // hash of named exports + their type shapes
    capabilities: string[],      // @needs() declarations harvested
    workers: WorkerSpec[],       // worker fn declarations
  }
}
```

This is the per-file work that the DSL pass produces. The `metadata` block is what makes incremental builds possible later (`incremental-graph.md`) — when one file changes, we use the metadata to figure out which other files are reachable from the change and which aren't.

What is **not** cached at this boundary: the bundler's output (the bundled ESM blob), the bytecode (`.qbc.zst`), the asset bytes themselves. The bundler runs after the cache and is cheap given that all input files are pre-processed. The bytecode + LZ4 step runs at the end and is too cheap to bother caching (~100–300 ms for a typical bundle; the cache lookup overhead would approach the work).

The cache is encoded as a single bincode blob per entry. One file read, one deserialize, done. Not separate `.js` + `.map` files (two reads, double the inode pressure on Windows).

## The cache key

The key is what determines correctness. Get it wrong — miss an input — and stale cache hits produce stale output, which means production bugs that only reproduce on machines with warm caches. The cache key is the most security-critical piece of this entire epic in the sense of "wrong here means wrong everywhere downstream."

The key is:

```
key = blake3(
  source_bytes ||                  // the file's source content
  dsl_plugin_version ||            // semver of @carbon/babel-plugin-dsl
  dsl_spec_version ||              // bumped only when DSL semantics change
  preset_options_hash ||           // hash of the build config (target, mode, etc.)
  transformer_version ||           // version of Bun.build or whatever transformer
  carbon_dsl_runtime_version       // version of @carbon/dsl-runtime (the imports)
)
```

Each input is included because changing it changes output:

- **`source_bytes`**: obvious. Different source produces different output.
- **`dsl_plugin_version`**: a bump to `@carbon/babel-plugin-dsl` may change visitor behaviour. Sometimes intentionally (new construct support); sometimes as a side effect (bug fix that changes lowering). Both invalidate cache.
- **`dsl_spec_version`**: separate from plugin version because the plugin can have backwards-compatible bumps (refactors, perf wins) that don't change output. The spec version bumps only when the lowering rules change. Decoupled so that we can ship plugin versions without invalidating the world.
- **`preset_options_hash`**: build mode (dev/release), target ES version, JSX runtime config, any user-supplied options to the DSL plugin. A change to "dev → release" should invalidate; a release-mode warm rebuild after a dev session should not see dev outputs.
- **`transformer_version`**: Bun.build's version (or esbuild's, or whatever). The transformer affects the post-TS-strip input to the DSL pass. Bumping Bun changes potential output, so it changes the key.
- **`carbon_dsl_runtime_version`**: the DSL plugin emits `import { __asset, __workerProxy, __invokeTyped } from "@carbon/dsl-runtime"`. If `@carbon/dsl-runtime`'s API surface changes (a renamed export), the lowering may need to change. Including the runtime version in the key avoids "I bumped the runtime and everything still uses old import names" bugs.

What's deliberately **not** in the key:

- The Solid preset version. The Solid preset runs *after* the cache boundary; bumping Solid doesn't change the cache value at this point. (It does invalidate everything downstream, but that's the bundler's problem, not the cache's.)
- The bundler's options. Same reason — bundler runs after the cache.
- The kernel version. The kernel runs the bytecode, not the cached DSL-pass output. Different kernel, same cache.
- The user's machine, OS, hostname, timezone, etc. The cache must be portable.

The hash is BLAKE3, not SHA-256. BLAKE3 is approximately 5× faster on modern x86 cores and tree-hashable for parallel input (we don't need parallel-hash for one file, but the speed alone is the reason). The hash is 256 bits; we keep all 256 to avoid any collision risk over the lifetime of any project.

The key is computed before parsing the file. On a cache hit, we skip the parse entirely.

## The cache layout on disk

Filesystem-sharded by hash prefix. The path is:

```
.carbon/cache/dsl/<key[0..2]>/<key>.bin
```

The shard prefix is two hex characters (256 buckets). For a 1000-file project with ~3 cache entries per file (one per source change since the cache was warmed), the cache holds ~3000 entries spread across 256 directories — roughly 12 entries per directory. That's well within the comfort zone for every filesystem we ship to.

Sharding matters more than it looks. Without it, a sufficiently large project produces a single directory with tens of thousands of files. Windows NTFS handles this poorly past ~10,000 entries (`FindFirstFile` slow paths kick in); macOS APFS is fine but `ls` becomes slow; ext4 is fine but `find` traversal slows down. Two-character hash prefixes solve all three. Three-character prefixes (4096 buckets) would also work but are more directories than necessary.

The `.bin` extension is bincode-encoded. We chose bincode over MessagePack because:

- Faster to encode/decode for our specific shape (Rust `serde` + bincode is ~3× MessagePack on equivalent structs).
- No schema-version concerns; bincode is opinionated about exact byte representation, which matches our "cache is internal, regenerate on bump" philosophy.
- No human-readability concerns (the cache is opaque to humans; if you need to inspect, write a small tool).

A cache entry's binary layout:

```
[magic: u32 = 0xC4B0_CACE]
[version: u32 = 1]                  // bumped when format changes; old entries become unreachable
[key_hash: [u8; 32]]                // re-encoded for integrity check at load time
[code_len: u32]
[code: [u8; code_len]]              // UTF-8 TSX text
[map_len: u32]
[map: [u8; map_len]]                // VLQ-encoded sourcemap
[metadata_len: u32]
[metadata: [u8; metadata_len]]      // bincode-serialized metadata struct
[crc32: u32]                        // CRC32 of everything above; integrity check
```

The CRC32 catches partial writes and disk corruption. A failed integrity check treats the entry as a miss (log a warning, recompute, write fresh).

Total size per entry on a typical 500-LOC TSX file: around 8–15 KB compressed (the `code` field dominates; bincode is verbose for strings but the strings are the input file's size class).

## The in-memory layer

In a long-running `carbon dev` session, hitting the disk for every cache lookup is wasteful — the same files get re-read across rebuilds. An in-memory LRU sits in front of the disk cache:

- Keyed identically (the BLAKE3 hash).
- Default size cap: 256 MB resident, configurable via `carbon.toml`.
- Eviction: LRU on entry size + access time.
- Populated lazily (on first cache hit, the entry moves from disk to memory; on subsequent hits, served from memory).

The hot-cold pattern is: hot reads from memory, cold reads from disk, both write to disk. On `carbon dev` shutdown the in-memory layer is discarded; on next startup it warms back up by demand.

For one-shot `carbon build`, the in-memory layer is unnecessary (the build is a single pass; nothing's read twice in the same run). Disable it for `build` to avoid wasted RAM.

## Where the cache sits in the pipeline

Cache lookup happens **after** module resolution (so the source file path is known) and **before** parsing. On a cache hit, the file is never parsed; we go straight from cache value to the bundler's input.

```
input file path
    ↓
read source bytes
    ↓
compute cache key (blake3 of source + versions + options)
    ↓
look up in-memory cache
    ↓ miss
look up disk cache at .carbon/cache/dsl/<key[0..2]>/<key>.bin
    ↓ miss
parse + run DSL pass + emit code+map+metadata
    ↓
write to disk cache
    ↓
populate in-memory cache
    ↓
hand result to bundler
```

On a hit, the path is shorter:

```
input file path
    ↓
read source bytes (still needed; there's no other way to compute the key)
    ↓
compute cache key
    ↓
look up in-memory cache
    ↓ hit
hand cached result to bundler
```

The cost of "read source bytes" is unavoidable — the key is content-derived, so we have to read the file. Reading a small TSX file from a warm OS cache is around 10 µs; the BLAKE3 hash of a few KB is around 1 µs; the in-memory map lookup is around 100 ns. **Total per-file overhead on a hit: ~50 µs.** Multiply by 200 files: ~10 ms. That's the magic 10 ms warm-rebuild number.

## Invalidation

The cache is content-addressed, so invalidation is automatic for the inputs encoded in the key:

- Source file changes → new content hash → new key → cache miss → recompute.
- DSL plugin version bumps → new key prefix (every key in the cache) → all old entries become unreachable → recompute on demand.
- DSL spec version bumps → same.
- Build config changes (dev → release, target ES version, etc.) → new `preset_options_hash` → new key prefix → recompute.
- Transformer or runtime version bumps → same.

What's **not** automatically handled:

- Disk corruption. The CRC32 catches this (per-entry).
- Old entries piling up. Without GC, every old version-prefix's entries sit on disk forever. The cache GC is described below.
- Externally-edited cache files. Don't do this. The CRC32 will catch direct edits, but it's not a security boundary; we trust the cache directory.

## Cache GC

Without garbage collection, the cache directory grows monotonically. Every plugin version bump leaves orphaned entries; every config change leaves orphaned entries. We don't want users to have a 50 GB `.carbon/cache/` after a year of project work.

The GC strategy is two-pronged:

1. **Time-based.** Delete entries older than `max_age` (default: 14 days) on `carbon dev` startup. A two-week window is long enough to cover branch switches and short release cycles, short enough to keep the cache size bounded.
2. **Size-based.** If the cache exceeds `max_size_mb` (default: 1024 MB), evict oldest entries until under the cap. LRU on `mtime` (not access time, which would require atime tracking and is slower).

Both are configurable via `carbon.toml`:

```toml
[build.cache]
max_age_days = 14
max_size_mb = 1024
```

The GC runs at `carbon dev` startup (one pass; doesn't block startup since it's async after the kernel launches). On `carbon build` cold runs, GC runs synchronously since the build is one-shot.

GC is robust against concurrent invocations — taking a flock on `.carbon/cache/.gc.lock` ensures only one GC runs at a time. If the lock is held, the new invocation skips GC for this run.

## Cache statistics and observability

The cache has a metrics counter exposed to the dev-loop event stream (per `01-cli/build-pipeline-integration.md`'s event protocol):

```
{ "type": "phase_progress", "phase": "dsl", "files_done": N, "files_total": M, "cache_hits": K, "cache_misses": L }
```

The dev-loop banner prints "200 files, 199 cache hits, 1 miss, 47 ms" so the developer can see whether the cache is working. If they see "200 files, 0 hits, 200 misses," something is wrong (their cache directory got blown away, or their config changed and invalidated everything).

`carbon doctor` can inspect the cache: count entries, total size, oldest entry, hit rate over the last N rebuilds (statistics are written to a small log at `.carbon/cache/.stats.json`, rolling 1000 rebuilds).

## Failure modes

Things that go wrong and how the cache handles them:

- **Disk full mid-write.** Atomic write pattern: write to `<key>.bin.tmp`, rename to `<key>.bin` (rename is atomic on every filesystem we support). On crash, the `.tmp` is orphaned; sweep on next GC.
- **Concurrent write to same key from two `carbon dev` instances.** Atomic rename means one wins; the other's write is overwritten. Both produce the same output (deterministic by key), so it doesn't matter.
- **Corruption (cosmic ray, bad sector).** CRC32 catches it. Entry is treated as miss; log warning; recompute.
- **`.carbon/cache/` is on a network filesystem.** Works but slow. Print a warning at first detection (file mtime resolution differs; rename-atomicity weaker on some NFS configs). Recommend local storage in the warning.
- **Two projects share `.carbon/cache/`.** Doesn't happen by default — the cache is per-project. If a user manually symlinks two projects' caches together, the keys are content-addressed so collision is unlikely (but possible if the projects use the same content + same versions). This is "user shot themselves in the foot" territory.
- **`.carbon/` is in a Docker volume that vanishes between builds.** The cache is treated as ephemeral and rebuilt cold every time. Acceptable for CI; document that CI runs benefit from caching `.carbon/cache/` to disk between runs.
- **The cache directory is checked into git.** Don't do this. Default `.carbon/cache/` to `.gitignore` in the project scaffold (`carbon create`).

## Property tests

The cache is correctness-critical. The test suite includes property tests for:

1. **Determinism.** Same input → same output → same key → same cache value. Run the same build twice on the same source; assert the cache hits the second time and produces byte-identical output.
2. **Invalidation completeness.** For each input in the cache key, mutate that input and assert the cache misses. (Mutate source by 1 byte → miss. Mutate plugin version → miss. Mutate spec version → miss. Etc.)
3. **No false hits.** Take a project with 100 files, vary one of the cache-key inputs, run a build, assert that no entry's cached output is byte-identical to the entry that would have hit (i.e., nothing accidentally reuses a stale entry). This is the highest-value test.
4. **CRC integrity.** Write a cache entry, corrupt one byte, read; assert the read returns "miss" (not "wrong data").
5. **Atomic write.** Simulate a partial write (truncate the file mid-write); assert the read returns "miss" (not garbage).
6. **GC correctness.** Populate cache with N entries of varying ages; run GC with `max_age=7`; assert all entries older than 7 days are gone, all younger ones are present.

Without these, the cache is a footgun. With them, the cache is one of the most reliable parts of the pipeline.

## Realistic numbers

Cold build, no cache (today's number):

- 200 files × 40–80 ms/file (Babel pipeline) = 8–16 s.

Cold build, cache empty but populating:

- 200 files × 40–80 ms/file = 8–16 s. Same as today, plus ~50 µs/file for cache writes (negligible).
- Cache populated for next build.

Warm build, cache hit on every file:

- 200 files × 50 µs/file (hash + lookup + memory hit) = 10 ms.

Edit-one-file warm build:

- 1 miss × 40–80 ms = 40–80 ms (rebuilding the changed file).
- 199 hits × 50 µs = 10 ms.
- **Total: 50–90 ms.**

Edit-one-file with `babel-future.md` Option A landed (Babel preset removal):

- 1 miss × 18–35 ms (slimmer Babel pass).
- 199 hits × 50 µs = 10 ms.
- **Total: 28–45 ms.**

Edit-one-file with Option C landed (DSL pass in Rust on `swc_core`):

- 1 miss × 1–3 ms.
- 199 hits × 50 µs = 10 ms.
- **Total: 11–13 ms.**

Each row is a multiplicative speedup. The cache compounds with everything.

## Comparison to other systems' caches

- **Vite's transform cache**: in-memory only, scoped to a dev session. Doesn't persist. Loses warm state across restarts.
- **esbuild's incremental API**: in-process, doesn't persist. Loses warm state across restarts.
- **Webpack 5's persistent cache**: filesystem-sharded, persistent across restarts. Conceptually similar to ours. We chose bincode over Webpack's pack-file format for simplicity.
- **Turbopack's cache**: persistent, content-addressed, much more sophisticated than ours (cross-machine via remote cache). Our v1 doesn't go remote; v1.1+ might.
- **SWC's transform cache**: per-file `.swc-cache/` directory. Same shape as ours. We chose `.carbon/cache/` for project-scoped grouping.
- **Bun's build cache**: persistent, opaque. Bun's bundler caches transformed modules. We sit upstream of the bundler, so our cache compounds with Bun's.
- **Bazel-style remote cache**: content-addressed remote cache (S3/R2/GCS). v1.1 nice-to-have for monorepo setups.

## What ships when

- **v0.5**: filesystem-sharded persistent cache. In-memory hot layer. CRC integrity. Time-based GC (default 14 days, no size cap). Property tests for determinism + invalidation. **This is the P0 commitment in the triage synthesis.**
- **v1.0**: size-based GC (default 1 GB cap). Cache statistics in the dev banner. `carbon doctor` cache inspection.
- **v1.1**: optional remote cache (S3/R2/GCS) for monorepo and team setups. Same key shape; backend differs.
- **v1.x**: opt-in SQLite backend for projects with >10k modules where the filesystem-sharded layout's directory count starts to matter.

The v0.5 ship is the entire payoff. Everything after is optimisation on top of an already-fast cache.

## What carbon-native specifically gets out of this

A typical session: developer opens `carbon dev` in the morning, leaves it running all day. They edit ~200–500 files over the course of work. Each edit triggers a rebuild. With today's pipeline: 8–16 s × ~300 edits = 40–80 minutes of waiting per day. With the cache: 50–90 ms × ~300 edits = ~30 seconds of waiting per day.

That's the user-facing pitch. The cache buys an hour of focused work back per day per developer. On a five-developer team, that's 25 person-hours per week, or roughly half a person's time. The engineering investment to ship the cache is one focused person-week. **The ROI is approximately 25× per week of operation.** No other piece of the roadmap has that ratio.

## Open sub-questions

1. **Should the cache be process-shared across multiple `carbon dev` instances on the same machine?** A user with five carbon-native projects open in five terminal tabs has five processes warming five in-memory caches independently. A shared in-memory cache (via shared memory or a lightweight cache daemon) would deduplicate. v1 ships per-process; revisit if anyone hits this in practice.
2. **Cache compression.** Cache entries are around 8–15 KB uncompressed. zstd at level 1 would shrink to ~3–5 KB at a cost of ~50 µs per encode/decode. Net effect on warm-build wall time: ±0 ms. Disk savings: ~3–5×. Worth it for size-bounded users; not worth it by default. Make it a config option.
3. **Cache entry verification under hash collision.** BLAKE3 has ~256 bits of effective collision resistance. Even at the cosmic-scale of every TSX file ever written by every developer in carbon-native's lifetime, collision probability is below cosmic-ray-flipping-RAM probability. We don't add a content-comparison check on hit. (If you ever want one, the entry stores the input source bytes alongside the output, so a collision check is trivial; skip in production.)
4. **What's the cache key for `.css` and `.svg` files?** Today CSS files are inlined as text by the bundler; SVGs are inlined as text or rasterized. Both need cache keys; both inherit the same scheme (BLAKE3 of file content + tool versions). Same machinery; different file extensions.
5. **Cache for non-source inputs (carbon.toml, plugin manifests).** Changes to `carbon.toml` invalidate the build pipeline but at a higher level than per-file caching. Today we restart the dev session on `carbon.toml` change. Could detect which fields changed and only invalidate affected parts. Not v1.0; nice for v1.x.
6. **Cross-platform path normalisation in the key.** A file at `src/foo.tsx` should produce the same cache key on Windows (`src\foo.tsx`) and Unix (`src/foo.tsx`). The path itself is not part of the key (only content), so this is fine. But the metadata's `imports` field has resolved paths; those need to be normalised to forward-slash before hashing. Detail; covered by tests.

These are tractable. None block the v0.5 ship.

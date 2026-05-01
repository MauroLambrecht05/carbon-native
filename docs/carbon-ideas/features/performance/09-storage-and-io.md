# 09 — Storage and IO

## The hierarchy

Disk latency, in modern numbers:

| Tier | Random read | Sequential read | Capacity |
|---|---|---|---|
| RAM (page cache) | 100ns | 10–80GB/s | RAM size |
| NVMe Gen4 | 50µs | 5–14GB/s | TB |
| NVMe Gen3 | 80µs | 2–3GB/s | TB |
| SATA SSD | 100µs | 500MB/s | TB |
| HDD 7200rpm | 5–10ms | 100MB/s | TB |
| Network share | 1ms+ | varies | varies |

The page cache makes the first column matter for hot data. When the
file is cold (just opened, or after eviction), you pay the next
column.

## SQLite — the most-deployed database in history, and how to tune it

SQLite is in every iOS and Android device, every Mac, every Chrome
profile, every Firefox profile. It is a single C file, a single .db
file, and an excellent fit for app-local storage.

The default config is conservative. Tunings worth applying:

```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA temp_store  = MEMORY;
PRAGMA mmap_size   = 268435456;   -- 256MB
PRAGMA page_size   = 4096;         -- match OS page; 8192 for some workloads
PRAGMA cache_size  = -64000;       -- 64MB cache (negative = KB)
PRAGMA wal_autocheckpoint = 1000;  -- ~1MB worth of WAL before checkpoint
PRAGMA foreign_keys = ON;
```

What each does:

- **`journal_mode = WAL`**: Write-Ahead Log. Writers don't block
  readers; durability handled via a separate WAL file. ~5–10× write
  throughput improvement over the rollback journal default. Required
  for any responsive app.
- **`synchronous = NORMAL`**: trade `FULL` (fsync after every commit)
  for `NORMAL` (fsync less aggressively, with WAL). On a power loss,
  recent committed transactions might be lost; the database itself is
  always consistent. ~10× faster for small commits. Acceptable for
  app-local data.
- **`synchronous = OFF`**: no fsync ever. Database can be corrupted
  by power loss. Use only for caches, never for user data.
- **`temp_store = MEMORY`**: temporary tables and indices live in RAM,
  not on disk. Faster sorts and complex queries.
- **`mmap_size`**: SQLite memory-maps the file up to this size; reads
  bypass the cache and the read syscall. Big read win.
- **`cache_size`**: in-memory page cache. Negative means KB; default
  (~2MB) is too small for app workloads.
- **`wal_autocheckpoint`**: how often to merge WAL back into main DB.
  Tradeoff between write amplification and read complexity.

Other useful pragmas:

- `PRAGMA optimize;` at app shutdown — analyzes tables and rebuilds
  statistics. Helps the query planner.
- `PRAGMA busy_timeout = 5000;` — wait up to 5s for a lock instead of
  failing immediately.

### When SQLite is the wrong choice

SQLite is row-oriented, write-amplifying for small updates, and slows
on very large datasets (>1B rows). For Carbon's typical needs (per-
app config, log/event store, cache index, search index) it is right.

If a Carbon app needs a vector store, time-series, or graph workload,
add a specialized database alongside.

## LMDB / sled — the KV alternatives

When the workload is "many small key-value lookups", a pure KV store
beats SQLite.

| | **LMDB** | **sled** | **redb** | **rocksdb** |
|---|---|---|---|---|
| Origin | OpenLDAP | Spacejam | Cargo crate | Facebook |
| Language | C | Rust | Rust | C++ |
| Approach | mmap'd B+tree | log-structured | B-tree, mmap | LSM tree |
| Read | very fast (mmap) | fast | very fast | medium |
| Write | medium | fast (sequential) | fast | very fast |
| Crash safety | excellent | excellent | excellent | excellent |
| Maturity | very mature | maturing | maturing | very mature |

For Carbon: LMDB is the safe pick (used by Firefox for its storage
backend, Wallet by Bitcoin Core, etc.). redb is the modern Rust
alternative that's easier to integrate and stable.

For typical app needs, just use SQLite. LMDB only when profile shows
SQLite as the bottleneck.

## Async file IO — io_uring, IOCP, kqueue

The classic POSIX `read`/`write` are blocking. Async wraps them in:

- A thread pool (boring, fine for low concurrency).
- Native async APIs (io_uring/IOCP/kqueue).

Tokio uses thread pools for file IO by default; opt into io_uring on
Linux via `tokio-uring`. The wins from io_uring on file IO:

- Zero syscalls in steady state for the submit/completion paths.
- Batch submission of many ops in one syscall.
- Lower context-switch cost.

For Carbon's workload (asset reads, log writes, occasional database
reads), the difference is rarely meaningful — files are either tiny
and cached or rare. Don't bother with io_uring for the asset path
until proof exists that the thread pool is the bottleneck.

## Direct IO — the trap

`O_DIRECT` (Linux) bypasses the page cache. Reads come straight from
the device into a user buffer; writes go straight to the device.
This is essential for databases that manage their own cache (and
SQLite's `mmap_size` is the equivalent for SQLite). It is **almost
always wrong for app data** because:

- Alignment: read/write offsets and buffer addresses must be 512-byte
  (or larger) aligned.
- Lost benefits: page cache is exactly what makes "open the same
  file twice" fast.
- Throughput: the kernel's read-ahead and write-back are tuned for
  most workloads.

Use only when implementing a cache or database that knows better than
the kernel. For Carbon: never.

## Sequential vs random; readahead

The kernel's read-ahead detects sequential reads and prefetches.
`madvise(MADV_SEQUENTIAL)` boosts this; `MADV_RANDOM` disables it.

For Carbon:

- **Asset bundle**: random access via index. `madvise(bundle, len,
  MADV_RANDOM)` to suppress wasted readahead.
- **Log/event store**: sequential append. Default behaviour is fine.
- **JS bytecode**: read once at startup. `MADV_SEQUENTIAL` then
  `MADV_DONTNEED` after eval (free the pages).

## File system tradeoffs

| FS | Platform | fsync cost | Notes |
|---|---|---|---|
| **APFS** | macOS | medium | copy-on-write; fast for small files |
| **NTFS** | Windows | medium | mature; defragmentation can hurt |
| **ext4** | Linux | low (data=ordered) | most common; tune `noatime` |
| **btrfs** | Linux | medium | CoW; compression option |
| **xfs** | Linux | low | great for big files, weak for small |
| **zfs** | various | high (default) | careful with many small fsync |

`fsync` cost on modern NVMe: 50–500µs. On HDD: 5–20ms. The largest
performance lever is **don't fsync per write; group**. SQLite's WAL
mode does this well.

### Durability tiers Carbon should expose

For app data writes:

- **`Critical`** — user content. Every write fsync'd. (Wallets,
  passwords, last-saved document.)
- **`Default`** — most app state. Fsync periodically.
- **`Cache`** — derived data. Never fsync; lose on power loss.

A Rust API like `db.put(key, value, Durability::Default)` codifies
this.

## Compression — when and which

| Algorithm | Encode (MB/s) | Decode (MB/s) | Ratio | Use |
|---|---|---|---|---|
| **lz4** | 500 | 3000 | ~2× | hot data, transient |
| **zstd -1** | 400 | 1500 | ~3× | general |
| **zstd -3** | 250 | 1500 | ~3.5× | balanced |
| **zstd -22** | 5 | 1500 | ~5× | one-shot ship |
| **brotli -11** | 1 | 400 | ~5× | static web assets |
| **zlib/gzip -6** | 50 | 400 | ~3× | legacy compat only |

For Carbon:

- **Asset bundle:** `zstd -22` at build time. Decompress on read.
  Best size at zero ship cost; decode is fast enough for hot path.
- **Log files:** `zstd -3` on rotation. Streaming.
- **In-memory caches:** `lz4` if memory-pressed; otherwise raw.

zstd offers **dictionaries** — a precomputed common-prefix model that
boosts compression for many small similar messages. Useful for log
events. Build dictionaries from a representative sample.

## Asset bundling — the core optimization

The single biggest win in app IO is **don't open thousands of small
files**. Each `open` is a syscall + path lookup (~5–50µs). Each small
file fragments the page cache.

The right design:

- One asset bundle file per app, mmap'd at startup.
- A small index at the start: `(asset_id, offset, len, hash)`.
- Asset access: `bundle[offset..offset+len]` — pointer arithmetic.
- Optional zstd compression per asset; decode on demand.
- Content-addressed: identical bytes deduped.

The DSL's `asset("./logo.png")` already implies a build-time
resolution. The runtime side should mmap the bundle once and serve
all asset reads from it.

Wins:

- 1 syscall for "open everything" instead of N for N assets.
- No filesystem fragmentation. The bundle is one big file.
- Demand-paged. Only assets actually read consume RAM.
- Easy to ship; one file to copy.

## Avoiding the small-file deluge

Concrete patterns to avoid:

- **Don't `walkdir` a config directory at startup.** Bake config into
  the binary.
- **Don't read 200 separate plugin manifests at startup.** Bake into
  the binary at build time.
- **Don't write per-event log files.** Use one log file with structured
  records (a CBOR/MessagePack stream, or a WAL-style append).
- **Don't store individual JSON files for cache entries.** Use SQLite
  or a KV store.

## Carbon-specific recommendations, ranked

1. **One mmap'd, content-addressed asset bundle.** Single biggest IO
   win. Effort: M.
2. **SQLite with WAL + tuned pragmas for app state.** Effort: trivial.
3. **`madvise(MADV_RANDOM)` on the bundle, `MADV_DONTNEED` on
   bytecode after eval.** Effort: S.
4. **Bake plugin manifests into the binary at build time.** No runtime
   directory walk. Effort: S.
5. **zstd-compress the bundle at build time.** Effort: S.
6. **Three-tier durability API on the database wrapper.** Effort: M.
7. **Log rotation with zstd compression.** Effort: S.

What to defer:

- io_uring file IO. Tokio's pool is fine.
- Custom KV store. SQLite/redb covers it.
- Per-asset on-disk encryption. If needed, do whole-bundle.

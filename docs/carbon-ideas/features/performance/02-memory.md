# 02 — Memory

> The fastest allocation is the one that does not happen. The second
> fastest is the one that hits a thread-local arena. The third is the
> one that hits a slab. Everything else is at the mercy of the
> system allocator and hence at the mercy of fragmentation, lock
> contention, and TLB pressure you cannot see.

## The hierarchy and the numbers

A 2024-era x86-64 desktop CPU memory hierarchy, approximate latencies:

| Level | Size (per core unless noted) | Latency | Bandwidth |
|---|---|---|---|
| L1 D/I cache | 32–48KB each | 4–5 cycles (~1ns) | ~1TB/s |
| L2 cache | 512KB–2MB | 12–15 cycles (~3ns) | ~500GB/s |
| L3 cache | 16–96MB shared | 35–50 cycles (~12ns) | ~250GB/s |
| DRAM (DDR5) | 8–128GB | 200–300 cycles (~70ns) | 60–80GB/s |
| NVMe SSD | TB | ~50µs | 5–14GB/s |
| Network (LAN) | — | ~100µs–1ms | 10Gb/s |

Apple Silicon is similar in shape but the unified memory architecture
makes GPU↔CPU sharing free of explicit copies (huge for Skia and image
decode).

A **cache line** is the granularity of memory transfer between levels.
On x86 it is 64B. On Apple M-series CPU cores it is 128B (this is
under-documented; treat 128B as the safe assumption when you write
multi-threaded code targeting macOS). Reading one byte and reading
all 64/128 bytes cost the same. Therefore: **pack hot fields into
a single line.**

A **TLB entry** maps one virtual page (4KB / 16KB / 2MB / 1GB) to
its physical frame. Modern CPUs have on the order of 64–128 L1 dTLB
entries plus an L2 of 1024–2048. A program that walks 100MB of memory
in 4KB-page-sized strides will TLB-thrash even when the data is in
L3. **Huge pages** (2MB on x86, 16MB on Apple, larger optionally)
solve this for big working sets.

## Allocators — the actual landscape

### What allocators do

A general-purpose allocator manages a heap by splitting requests
into size classes, keeping per-thread caches of free blocks (to avoid
locking on the common path), and serving large requests via `mmap`
directly. The scoreboard is throughput, fragmentation, multi-thread
scaling, RSS, and worst-case latency.

### The contenders

| Allocator | Origin | Strengths | Weaknesses | Typical use |
|---|---|---|---|---|
| **glibc `ptmalloc2`** | Doug Lea legacy | Default everywhere | Heavy locking; fragments under churn; glibc-only | Default; do not stay |
| **musl** | Rich Felker | Simple, secure | Single global lock historically; recent versions improved but still slow under contention | Static-linked tiny binaries |
| **jemalloc** | FreeBSD / FB | Best fragmentation behaviour for long-lived servers; tunable | Background threads spin; complex; ~1MB+ overhead | Servers, Firefox |
| **tcmalloc** | Google | Fast for many small allocations; good MT scaling | Memory bloat in some workloads; complex internals | Chrome (older), Google services |
| **mimalloc** | Microsoft Research | Smallest fast path (~10–15 instructions); excellent MT scaling; tiny code | Less battle-tested in long-running daemons | Recommended default for new apps |
| **snmalloc** | Microsoft Research | Designed for sharing across threads with RCU-ish reclamation; very low contention | Less mature; bigger binary impact | High-thread-count workloads |
| **scudo** | LLVM | Hardened (AddressSanitizer-lite) | ~2× slower than mimalloc | Security-critical; avoid for perf |
| **rpmalloc** | Mattias Jansson | Very small footprint; lock-free | Less polished | Embedded |

Benchmarks vary by workload. The reliable headline numbers (mimalloc
paper, tcmalloc benchmarks, Microsoft snmalloc paper):

- mimalloc beats glibc ptmalloc2 by **15–40%** on multithreaded
  small-object workloads.
- mimalloc beats jemalloc by **0–15%** depending on workload (allocation
  size distribution, free-pattern locality).
- Switching from glibc to mimalloc on a typical Rust app yields
  **5–25% throughput** with no other change.

### Recommendation for Carbon

**mimalloc, statically linked, as the global allocator on all platforms.**

Reasons specific to Carbon:

- The workload is many small short-lived allocations (signals, Solid
  reactive nodes, scene-graph deltas, IPC envelopes) plus a few large
  long-lived ones (asset caches, glyph atlases, JS heap). mimalloc's
  size-class heuristics handle this well.
- mimalloc's heap is per-thread by default. The engine is multi-threaded
  (UI, render, plugin tasks). No lock contention.
- The fast path is ~10 x86 instructions, mostly load+compare+swap on
  the thread-local free list. Hard to beat without bespoke arenas.
- Static link adds ~30KB of code. Negligible.
- Cargo: add `mimalloc = "0.1"` and at the top of `main.rs`:
  ```rust
  #[global_allocator]
  static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
  ```
  That's it.

Disable mimalloc's `secure` and `debug` features for release. Disable
`local_dynamic_tls` if Tokio's TLS scheme conflicts.

**Where mimalloc is not enough:** the JS heap (QuickJS has its own
allocator hooks), the glyph atlas (slab), and any per-frame arena (see
below). Use bespoke allocators for those.

## Arena, slab, and pool allocators

A general allocator solves the general problem and pays the general
price. When the lifetime or size of allocations is predictable, you can
build something faster.

### Bump arenas

A bump arena is a single contiguous buffer with a head pointer. Every
allocation is `head += size; return old_head`. There is no free, only a
batch reset that moves head back to zero. Allocation cost: 2–4 cycles.
Free cost: 0.

**Where Carbon wins with arenas:**

- **Per-frame layout arena.** Taffy nodes used during a layout pass are
  all freed together at the end of the pass. Arena.
- **Per-frame draw-list arena.** Skia ops recorded into a `draw {}`
  block are freed together when the picture is replaced or the frame
  ends.
- **Per-IPC-message arena.** Decoded IPC messages live for one
  scheduler tick.
- **AST arenas in the Babel pass.** (Build-side; doesn't affect
  runtime, but the Babel pass is your dev loop, see chapter 11.)

Crates: `bumpalo` is the standard. Supports `Vec`, `String`, custom
collections.

### Slab allocators

A slab keeps a free list of fixed-size objects of one type. Every
allocation is "pop from free list"; every free is "push to free list".
Cost: 2–3 cycles each. No fragmentation by construction.

**Where Carbon wins with slabs:**

- **Signal nodes.** Solid signals (and Char signals) are uniform-shape
  reactive nodes. Tens of thousands per app. Slab them.
- **Scene-graph nodes.** Same.
- **Effect closures.** If their captured environment is bounded.
- **Plugin command envelopes.** The IPC has a fixed envelope shape.

Crates: `slab` (incidental indices), `typed-arena` (per-type), or roll
your own with `Vec<T>` + free list of indices. Bench all three for
your specific access pattern; the differences are real.

### Free lists / object pools

When you have a pool of resources (buffers, vectors with capacity) that
can be reused, keep them on a free list rather than dropping. Avoid
`Vec::new()`; reuse:

```rust
let mut buf = pool.acquire();  // pop or alloc
build_ipc_message(&mut buf);
pool.release(buf);  // truncate then push
```

`Vec::clear()` keeps capacity. So does `String::clear()`. This is the
free perf you get in any hot loop.

Specific pools Carbon should ship:

- **String buffer pool.** For JSX→draw-call lowering at runtime, formatting
  text labels, log lines.
- **`Vec<u8>` pool.** For IPC message construction.
- **`HashMap<String, Value>` pool.** For decoded bytecode constants
  during eval, plugin RPC frames.

## Cache lines and false sharing

When two threads write to two variables that happen to live on the same
cache line, every write invalidates the other thread's copy. The cache
coherence protocol (MESI / MOESI / MESIF) shuttles the line back and
forth. Cost: ~70ns per ping-pong instead of ~1ns for an uncontended L1
write. Throughput collapses by 30–100×.

**This is invisible without tooling.** The fix is to pad such variables
to a cache line.

```rust
#[repr(align(64))]   // 128 on Apple Silicon for full safety
struct PaddedAtomic(AtomicU64);
```

Or `crossbeam_utils::CachePadded<T>`. Use this on:

- Per-thread counters that are read by other threads (telemetry, frame
  counters).
- Single-producer-single-consumer ring-buffer head/tail pointers (the
  classic case; see `06-ipc-and-plugin-boundary.md`).
- Statistics structs in the scheduler.

**Apple Silicon caveat:** the L1/L2 line is 64B but the prefetcher and
some inter-cluster transfers are 128B-granular. For multi-thread
correctness, treat 128B as the unit.

## NUMA — when it matters and when to ignore it

Non-Uniform Memory Access: on multi-socket servers and large
workstations (Threadripper, Xeon dual-socket), each CPU socket has
local DRAM with low latency, plus remote DRAM via the interconnect
(QPI / UPI / Infinity Fabric) at 1.5–3× the latency.

For Carbon **on a typical user laptop or single-socket desktop, NUMA
is irrelevant.** The whole CPU is one NUMA node.

Where it does matter:

- Carbon used as the GUI for a workstation tool on Threadripper Pro.
- Carbon used to compose data from a worker pool that's pinned to
  another socket.

When relevant, the rule is **first-touch policy**: the page is allocated
on the NUMA node of the thread that first wrote to it. So if the
render thread wants its scene graph local, it should `mmap` then
write-touch from the render thread, not from `main`. Linux:
`numactl --localalloc`. Windows: `VirtualAllocExNuma`.

Don't add NUMA awareness preemptively. Add a `#[cfg(target_has_numa)]`
hook only when a profile shows it.

## Page sizes and huge pages

Default page size: 4KB on x86, 16KB on Apple Silicon, configurable on
Linux/Windows. Huge pages: 2MB and 1GB on x86, 16MB on ARM.

Why care: TLB pressure. A 64MB working set in 4KB pages is 16384 pages
— far more than the dTLB can hold. Same set in 2MB pages is 32 pages —
sits comfortably in the dTLB. TLB miss → page-table walk → 4 memory
loads worst case. Skia's path tessellation, Taffy's node arrays, and
the JS heap are big enough to feel TLB pressure.

### Linux: Transparent Huge Pages (THP)

`madvise(addr, len, MADV_HUGEPAGE)` opts a region in. Kernel will try
to coalesce into 2MB pages opportunistically. Cost: occasional latency
spike when the kernel does the coalescing. THP set to `always` system-
wide has caused real problems for low-latency workloads (Linux databases
famously turn it off). For Carbon, prefer `madvise` opt-in for known-
large regions: the JS heap, the glyph atlas, the asset bundle.

### Windows: Large Pages

Requires `SeLockMemoryPrivilege`, which the user normally lacks.
Therefore: **do not depend on Windows large pages.** Use them only
behind a feature flag for power-user/server scenarios.

### macOS: Superpages

`vm_allocate` with `VM_FLAGS_SUPERPAGE_SIZE_2MB` works on x86 macOS;
ARM64 macOS uses 16KB base pages and the kernel handles aggregation
itself. Trust it.

### Recommendation

Only opt into huge pages for regions ≥16MB and known-long-lived. Glyph
atlas, JS heap, asset bundle. For everything else, the kernel knows
better.

## Memory ordering

The C++/Rust atomic memory orders, from cheapest to strictest:

| Order | What it guarantees | Cost on x86 | Cost on ARM |
|---|---|---|---|
| `Relaxed` | atomicity only; no order | free (plain load/store) | free (LDR/STR) |
| `Acquire` (load) / `Release` (store) | half-fence; pairs across threads | free on x86 (TSO) | small (LDAR/STLR) |
| `AcqRel` | RMW with both halves | LOCK prefix or CAS | LDAXR/STLXR pair |
| `SeqCst` | total order across all threads | LOCK + MFENCE | DMB ISH |

x86 is "Total Store Ordering" — loads and stores are already mostly
ordered. Acquire/Release are free; SeqCst costs an `MFENCE` (~30
cycles).

ARM is weakly ordered. Each acquire/release barrier is real.

**For Carbon's hot paths:**

- Frame counter, statistics: `Relaxed`.
- Lock-free ring buffer head/tail (SPSC): `Acquire`/`Release` is the
  textbook correct pairing.
- Anything where you actually need a globally consistent observation
  (a "shutdown requested" flag read from many threads): `SeqCst` is
  fine; it's not a hot path.

Default to `SeqCst` only when you can't reason about it. The cost
matters in tight loops; it doesn't matter elsewhere.

## Atomics, mutexes, RCU, epoch reclamation

For shared mutable state Carbon will face four classes of solution.

### Mutex (parking_lot::Mutex preferred over std::sync::Mutex)

`parking_lot::Mutex` is smaller (1 word), faster on uncontended path,
and has no poison wrapper. Use it. Cost: uncontended lock+unlock is
~20–40 cycles. Contended: yields to OS, which is hundreds of µs.

### RwLock

`parking_lot::RwLock`. Multiple readers, single writer. Cost is higher
than Mutex on the read path (~50–80 cycles uncontended) because of the
counter dance. Use only when you actually have a read-heavy
multi-reader pattern.

### Atomics

Lock-free counters, flags, single-word state. Read/write is ~1–3 cycles
uncontended.

### RCU / epoch reclamation (`crossbeam-epoch`, `seize`)

For data structures where readers vastly outnumber writers and you
cannot afford to lock on the read path: scene-graph snapshots, plugin
table, configuration. Readers acquire an epoch token (cheap, no atomic
on uncontended path); writers swap a pointer; old data is freed when
all readers have moved past its epoch.

Use cases in Carbon:

- Plugin table (read once per FFI call by every JS callsite, written
  rarely on plugin reload).
- Layout result snapshot read by hit-test thread.
- Capability set read by every native call.

Cost: `crossbeam-epoch::pin()` is ~5–10 cycles uncontended; pointer
swap on writer side is one CAS plus deferred drop. Compared to
`RwLock<HashMap>` at 50+ cycles per read.

### Crossbeam vs Tokio sync primitives

Tokio's `tokio::sync::Mutex` is async — it can yield. Don't use it as
a regular mutex; the async machinery costs hundreds of cycles per
acquire. Use `parking_lot::Mutex` inside async code; only use
`tokio::sync::Mutex` when you genuinely must hold the lock across an
`.await`.

## mmap vs malloc for large buffers

| Aspect | malloc (heap) | mmap (anonymous) |
|---|---|---|
| Allocation cost | µs (size class), or ms (large) | one syscall |
| Page-aligned | no | yes |
| Returns to OS | depends; jemalloc/mimalloc may not | yes on `munmap` |
| MADV_DONTNEED | works | works |
| Fragmentation | yes | no (whole region) |
| Best for | < 1 MB | ≥ 1 MB |

For Carbon's big buffers (asset bundle, glyph atlas backing, JS
bytecode region, IPC ring buffer), use `mmap` directly. Pass
`MAP_POPULATE` on Linux if you want the pages prefaulted; pair with
`madvise(MADV_HUGEPAGE)` if applicable.

For Windows: `VirtualAlloc` with `MEM_RESERVE | MEM_COMMIT`.

## Zero-copy patterns

Allocations are expensive. Copies are sometimes worse. The zero-copy
toolkit:

- **`Bytes` / `BytesMut`** (the `bytes` crate). Reference-counted
  contiguous byte buffer with cheap slicing. The standard for IPC
  message buffers and HTTP body handling.
- **`Arc<str>` / `Arc<[u8]>`.** Shared, immutable. One allocation,
  many readers.
- **`smol_str` / `compact_str`.** Small-string optimization: strings
  ≤ 22 bytes (`compact_str`) or ≤ 23 bytes (`smol_str`) live inline,
  no allocation. Worth using everywhere strings are short.
- **String/symbol interning.** A global atom table (à la SpiderMonkey
  atoms): every literal string ever seen is registered once, and
  callers get a 4-byte ID. Lookup, hash, compare are integer ops.
  Carbon's plugin command names, signal names, asset paths, and event
  names are all candidates. Use `string-interner` or `lasso`.
- **Slice deduplication via content hashing.** Asset bundle:
  content-address by hash. Identical PNGs deduped at build time.

## Interning specifically

The shape: an `AtomTable` is `(Vec<Arc<str>>, HashMap<&str, AtomId>)`.
On insert, hash the string; if present, return existing id; else push
and assign. Reads are integer compares.

Carbon should ship at least three atom tables:

1. **Plugin/command names.** ~hundreds of strings.
2. **Signal names.** Per-app, ~thousands. Probably scoped per-realm.
3. **Asset paths.** ~hundreds.

QuickJS already has its own atom table for property names; it's per-runtime.
The Rust side needs its own.

## QuickJS GC and the generational hypothesis

QuickJS uses **reference counting** for object lifetime, plus a
**cycle collector** invoked on demand. There is no generational nursery.
This means:

- Every object allocation increments a counter; every drop decrements.
  Cost: 2 atomic ops per scope crossing if `Send`.
- Cycles (parent → child → parent) are not freed until the cycle
  collector runs. Default trigger: heap size doubled since last run.
- The cycle collector is mark-sweep across the whole heap. O(live
  objects). On a 50MB JS heap this can be 5–20ms — a frame-time
  killer if it lands during animation.

**Tuning levers:**

- `JS_SetMemoryLimit(rt, limit)` — caps heap; OOM rather than thrash.
- `JS_SetGCThreshold(rt, threshold)` — explicit threshold instead of
  doubling.
- `JS_RunGC(rt)` — call manually during idle (between frames, on
  navigation). This is the right move for an interactive app.

**The generational hypothesis** ("most objects die young") is what
makes V8/SpiderMonkey/JSC fast. QuickJS does not benefit from it. The
counterpunch is **don't allocate on hot paths**. Specifically:

- Don't allocate strings; reuse buffers.
- Use `TypedArray` for numerical hot data; the storage is a single
  ArrayBuffer the GC barely touches.
- Pass numbers as tagged ints when possible (QuickJS NaN-boxes
  small-int values; passing 0–2³¹ fits without allocation).
- Avoid closures over mutable state in hot loops — closures allocate.

See chapter 5 for the full QuickJS treatment.

## Drop ergonomics and niche optimization

Rust's enums use a "niche" — an unused bit pattern of the inner type
— to encode the discriminant for free. `Option<NonZeroU64>` is 8 bytes,
not 16, because `0` becomes `None`.

Reorder struct fields to:

1. Put the largest-aligned fields first (avoid padding).
2. Group mutually-exclusive states behind a single enum so the niche
   is reused.
3. Use `NonZeroU32` for handles (plugin handles, asset handles, signal
   IDs). Free `Option` for sentinels.

`#[repr(C)]` only when crossing FFI; the default `#[repr(Rust)]` lets
the compiler reorder for niche optimization.

`MaybeUninit<T>` for buffers you'll fill before reading; saves the
zero-init pass.

## Drop order

Rust drops fields in declaration order. For RAII handles that
must be released in a specific order (e.g., a Skia surface must drop
before the GrContext that owns its allocator), declaration order
matters. This is a correctness issue; perf-relevant only when drop is
expensive (Skia surface drop syncs with GPU).

## Carbon-specific recommendations

In priority order:

1. **`mimalloc` as global allocator.** One-line change. ~10–20%
   improvement on allocation-heavy workloads. Effort: trivial.
2. **Per-frame bumpalo for layout, draw recording, IPC decoding.**
   Hot allocations vanish. Effort: M (touch a few sites).
3. **Slab allocator for signals and scene-graph nodes** (Char-side).
   Effort: M; design from the start.
4. **String/atom interning for plugin names, signal names, asset
   paths.** Effort: S.
5. **`compact_str` everywhere a string is < 24 bytes.** Effort: S
   (codemod).
6. **CachePadded counters** in the scheduler. Effort: trivial.
7. **`madvise(MADV_HUGEPAGE)` on the JS heap and asset bundle once
   they exceed 16MB.** Effort: trivial.
8. **`crossbeam-epoch` for the plugin table and capability set.**
   Effort: M.
9. **Manual `JS_RunGC` call during idle frames.** Effort: trivial;
   prevents stutter.
10. **`mmap` for the asset bundle and IPC ring buffer**, not heap.
    Effort: S.

What to defer:

- jemalloc background thread tuning. Not using jemalloc.
- snmalloc evaluation. Wait until mimalloc shows a problem.
- Custom slab implementations. `slab` and `typed-arena` are good.
- Hand-rolled lock-free hashmaps. Use `dashmap` or epoch-based until
  proven insufficient.

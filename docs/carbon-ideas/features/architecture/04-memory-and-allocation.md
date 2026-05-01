# 04 — Memory and Allocation

A UI runtime allocates millions of small objects per session: virtual nodes, layout boxes, draw operations, signal subscribers. The allocator and ownership shape determine cache behavior, GC-style pause spikes, and steady-state RSS.

---

## D-031 — Allocator

**Decision.** What's the global allocator?

**Options.** Default Rust allocator (system malloc); mimalloc; jemalloc; snmalloc.

**Tradeoff matrix.**

| Option | Steady throughput | Multithread scaling | Fragmentation | Binary size | Linker friction |
|---|---|---|---|---|---|
| System | varies | + | + | ++ | ++ |
| mimalloc | ++ | ++ | ++ | + | + |
| jemalloc | ++ | ++ | + | + | + |
| snmalloc | ++ | ++ | + | + | − |

**Deep dive.**

The default "system" allocator is glibc's ptmalloc2 on Linux, Microsoft's segment heap on recent Windows, and `nano + scalable malloc` on macOS. Of these only macOS's is genuinely good; ptmalloc2 has well-known multithread contention issues (per-arena locks, but the arena assignment is sticky, and bursty multi-thread allocation on one arena thrashes); Windows' segment heap is an improvement but still inferior to mimalloc on benchmarks.

mimalloc, written by Microsoft Research, is a free-list-sharded slab allocator. Its key insight: separate the *thread-local fast path* (no atomics, just push/pop on a per-thread list) from the *cross-thread slow path* (atomic free list per page). For UI workloads where most allocations are short-lived (per-frame transient data) and stay on the thread that allocated them, mimalloc's fast path is essentially three instructions: read top of free list, write next, return. jemalloc is comparable for general-purpose workloads but slightly heavier because it uses size classes that round up more aggressively.

snmalloc (also Microsoft) is the latest contender, optimized for multi-process patterns; it is excellent but more recent and has tooling friction (jemalloc and mimalloc both have polished Rust crates — `tikv-jemallocator`, `mimalloc`).

The 5–15% improvement over system allocator is real and free — you change one line:

```rust
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
```

On macOS the win is smaller (Apple's allocator is competitive); on Linux it's substantial.

**Verdict.** **mimalloc, with an env-var/feature-flag escape to system malloc for debugging.** Flips never; v2 may evaluate snmalloc.

**Confidence.** High. **Rank.** ★★★★

---

## D-032 — Scene-graph ownership

**Decision.** How are scene-graph nodes owned and referenced?

**Options.**

- **Slotmap of nodes, opaque `NodeId` handles** (Carbon's stated path).
- **`Arc<Node>` directly, traversed by pointer.**
- **Arena per frame, nodes allocated from it.**
- **Persistent functional tree (immer-style structural sharing).**

**Tradeoff matrix.**

| Option | Cache locality | Mutation cost | Cycle safety | GC-pause character |
|---|---|---|---|---|
| Slotmap+ID | ++ | + | ++ | none |
| Arc<Node> | + | + | − (cycles leak) | none (refcount overhead) |
| Arena/frame | ++ | ++ | n/a | bulk free, no spikes |
| Persistent | + | − (allocation per change) | ++ | none |

**Deep dive.**

Slotmap is a generational arena: a `Vec<Slot<T>>` plus a free list. Each `NodeId` is `(index, generation)`. Insertion finds a free slot and increments its generation; deletion marks the slot free and bumps the generation, so old IDs naturally become invalid. Lookups are O(1) and cache-friendly because nodes live contiguously. The cost: nodes cannot move (so internal pointers between nodes use IDs, not refs), and you cannot store mut references to two different nodes at once without `get_disjoint_mut` or unsafe.

Direct `Arc<Node>` works for small trees but suffers when the graph has many cross-references — every `Arc::clone` is an atomic increment, every `Drop` is an atomic decrement. With millions of node-references during a frame, this is measurable. Cycles also leak silently unless you mix in `Weak`, which complicates traversal.

Frame arenas (e.g., `bumpalo`) are perfect for *transient* per-frame allocations (the layout temp tree, the paint op-list scratch). They cannot back the long-lived scene graph because the scene graph survives across frames. The hybrid pattern — slotmap for retained nodes, bumpalo for per-frame work — is the right shape.

Persistent functional trees (immer.js, Clojure-style) are great for state where you want time-travel debugging or undo for free. The cost is that every mutation allocates a new path from root; for a 1000-node tree changing one leaf, that's ~10 allocations per change. Carbon's reactivity is fine-grained at the *signal* level (not the tree level), so persistent trees are over-engineering.

**Verdict.** **Slotmap of `Node` with opaque `NodeId`, plus per-frame `bumpalo` arenas for transient data.** Flips never; this is foundational.

**Confidence.** Medium (on slotmap specifics; the *direction* is high-confidence). **Rank.** ★★★★★

---

## D-033 — Reference counting strategy

**Decision.** Where to use `Arc` vs `Rc` vs neither?

**Options.**

- **`Arc` everywhere shared.**
- **`Rc` on UI thread, `Arc` for cross-thread; `Send + Sync` discipline at boundaries.**
- **Slot indices everywhere; no refcounts.**

**Tradeoff matrix.**

| Option | Atomic cost | Code complexity | Cross-thread safety |
|---|---|---|---|
| Arc only | − | ++ | ++ |
| Rc + Arc split | + | + | + |
| Index-only | ++ | − | ++ |

**Deep dive.**

`Arc` increments and decrements use `fetch_add` / `fetch_sub` with appropriate orderings (Relaxed for clone, Release for drop, Acquire fence for last drop). On x86 these compile to `lock xadd` — one instruction, but it has a memory-fence side effect that flushes the store buffer. On ARM (M-series Macs, mobile) it's even more visible. `Rc` uses non-atomic counters, which compile to one ALU op.

For tight inner loops on the UI thread (signal subscriber walks, scope tracking), `Rc` is materially faster. For things shared across threads (the scene graph, a signal value's storage), `Arc` is mandatory.

The discipline: anything strictly UI-thread-confined uses `Rc`; the moment a value can be observed from another thread it becomes `Arc`. Signal *values* are `Arc<dyn Any + Send + Sync>` because plugin threads write them; signal *subscribers* are `Rc<dyn Fn>` because they only run on the UI thread. The boundary is enforced by the type system.

**Verdict.** **`Rc` on UI thread structures, `Arc` for cross-thread. Avoid `Arc` in hot loops by sharing one clone among many borrowers.** Flips never.

**Confidence.** High. **Rank.** ★★★

---

## D-034 — Frame arena allocator

**Decision.** Allocate per-frame transient data from a bump arena?

**Options.**

- **`bumpalo` arena, reset between frames.**
- **Default allocator with care.**
- **Custom slab arena with object pool.**

**Tradeoff matrix.**

| Option | Throughput | Footprint | Drop semantics |
|---|---|---|---|
| bumpalo | ++ | + (high water mark) | ++ (drop is O(1) reset) |
| default | + | + | + |
| slab pool | ++ | + | + |

**Deep dive.**

A bump arena is a `Vec<u8>` plus a cursor. Allocate by advancing the cursor; "free" by resetting the cursor. There is no free-list, no metadata per allocation; cache behavior is perfect because allocations are sequential. The catch: you cannot free individual allocations, and any `Drop` impl on objects in the arena either runs at reset (if you track them — `bumpalo`'s `Bump::with_capacity` plus `bumpalo::collections`) or never runs (which is fine for `Copy` types).

For Carbon's per-frame scratch — the layout temp boxes, the dirty-region rect lists, the paint op-list builder — bumpalo is optimal. For long-lived data (the scene graph, signal values, plugin state), the regular allocator (mimalloc) is right.

The hidden win: bumpalo plus typed-arena patterns reduce *allocator-induced cache thrashing*. With mimalloc serving 100k tiny allocations per frame, the cache is full of allocator metadata. With bumpalo, the allocator is a single cursor; the cache is full of *your* data.

**Verdict.** **`bumpalo` for per-frame scratch; document the boundary.** Flips never.

**Confidence.** High. **Rank.** ★★★★

---

## D-035 — Small-vector usage

**Decision.** Use `smallvec`/`tinyvec` for hot-path collections?

**Options.** `Vec` everywhere; `SmallVec<[T; N]>` selectively; `tinyvec` (no-unsafe).

**Tradeoff matrix.**

| Option | Allocation rate | Cache | Code complexity |
|---|---|---|---|
| Vec | normal | + | ++ |
| SmallVec | low | ++ | + |
| tinyvec | low | ++ | + |

**Deep dive.**

A `SmallVec<[T; 8]>` keeps up to 8 elements inline (in the SmallVec struct itself, on the stack or in the parent struct) and only spills to a heap allocation when capacity exceeds 8. For places where the typical case is 0–4 items but the worst case is hundreds (a node's child list, a signal's subscriber list, a layout's measure cache), SmallVec eliminates the common-case allocation entirely.

The cost: `SmallVec` is bigger than `Vec` (because it carries the inline buffer regardless), so storing a million of them in another container wastes memory. The right rule: SmallVec for collections that are themselves heap-allocated rarely, and where the inline cap matches the typical size.

`tinyvec` avoids `unsafe` (so safer on MIRI, Loom, fuzzing) but requires `T: Default` and is slightly less ergonomic. For Carbon's mostly-internal hot paths, SmallVec is fine.

**Verdict.** **`smallvec` for child lists (cap 4), subscriber lists (cap 2), draw-op-lists (cap 16).** Profile-driven; not blanket.

**Confidence.** High. **Rank.** ★★

---

## D-036 — String handling

**Decision.** Storage strategy for short, shared, and immutable strings?

**Options.** `String` everywhere; `compact_str` for short; `Arc<str>` for shared; string interner.

**Tradeoff matrix.**

| Option | Allocation overhead | Memory per short string | Comparison cost |
|---|---|---|---|
| String | normal | 24 + heap alloc | full bytes |
| compact_str | none for ≤24B | inline | full bytes |
| Arc<str> | refcount | 16 + shared heap | pointer-eq if interned |
| Interner (lasso) | one-time | 4-byte ID | integer-eq |

**Deep dive.**

A `String` on 64-bit is 24 bytes (ptr+len+cap) plus a heap allocation. A 5-character class name like "view" pays 24 bytes of struct + at least 16 bytes of heap (allocator alignment) = 40 bytes for 5 bytes of data. `compact_str` packs strings up to 24 bytes inline using SSO (small-string optimization); the discriminator bit lives in the high byte, exploiting the fact that `len` for short strings is always small.

For component names, signal names, plugin identifiers — strings that recur — string interning is even better. `lasso` gives you a `Spur` (a 4-byte ID) per unique string, and `O(1)` resolution back to `&str`. Comparisons become integer comparisons.

Carbon's compile-time DSL means most strings are *known at build time*: component class names, plugin command names, capability identifiers. These should be interned at boot — or better, replaced with numeric IDs at compile time. The runtime never sees `"my-plugin.ping"`; it sees `CommandId(0x1234)`.

**Verdict.** **`compact_str` default; numeric IDs at compile time for known-static strings; `Arc<str>` for user-supplied shared strings.** Interner for runtime-discovered names.

**Confidence.** Medium. **Rank.** ★★

---

## D-037 — Memory pressure handling

**Decision.** What happens under memory pressure?

**Options.**

- **Soft caches with watermarks; evict on pressure.**
- **Fixed budgets per subsystem.**
- **No handling — let OS swap or OOM.**

**Tradeoff matrix.**

| Option | Worst-case behavior | Code complexity | UX under pressure |
|---|---|---|---|
| Soft caches | + | + | + |
| Fixed budgets | ++ | + | + |
| No handling | −− | ++ | −− |

**Deep dive.**

A long-running app accumulates: image cache, font glyph cache, decoded asset cache, plugin warm state. Without bounds, RSS creeps. The OS will eventually tell you (via `MEMORYSTATUSEX` on Windows, `os_proc_available_memory` on macOS, `/proc/meminfo` on Linux). The Compose Desktop and SwiftUI patterns: each cache has a soft limit; on memory pressure event, drop to half. macOS has the `dispatch_source` `DISPATCH_MEMORYPRESSURE_WARN` / `_CRITICAL` API; Windows has `RegisterWaitForLowMemoryNotification`; Linux has `psi` or simply observing `MemAvailable`.

Carbon's caches: glyph cache (Skia owns), image cache (host owns), JS bytecode (rQuickJS owns), plugin warm state (plugin owns). The host should expose a `MemoryPressure` signal that all caches subscribe to; on `Critical`, drop everything droppable. This is mostly defensive coding with low ongoing cost.

**Verdict.** **OS pressure events, soft caches with watermarks, telemetry on evictions.** Flips never.

**Confidence.** Medium. **Rank.** ★★

---

## D-038 — Hash map

**Decision.** Default `HashMap` choice.

**Options.** `std::HashMap` (SipHash, DoS-resistant); `ahash`; `fxhash`/`rustc-hash`; `gxhash`.

**Tradeoff matrix.**

| Option | Throughput | DoS resistance | Determinism (across runs) |
|---|---|---|---|
| std (SipHash) | + | ++ | − (per-process seed) |
| ahash | ++ | + | depends |
| fxhash | ++ | −− | + |
| gxhash | ++ | + | depends |

**Deep dive.**

`std::HashMap` defaults to SipHash-1-3 with a per-process random seed. This is the right default if hash inputs come from untrusted sources, because an attacker cannot pre-compute collision chains. The cost is ~3× slower hashing than a non-crypto option.

`ahash` uses AES-NI hardware instructions on x86 and similar on ARM; it's roughly 2× faster than fxhash and orders of magnitude faster than SipHash, while being collision-resistant in practice for non-adversarial inputs. For Carbon's *internal* maps (slotmap dense indices, plugin registry, signal subscribers) where keys come from your own code, `ahash` or `fxhash` is fine. For maps holding *user input* (HTTP headers, JSON keys from a network response, plugin RPC payloads), keep SipHash.

The discipline: a `CarbonHashMap<K, V>` type alias defaulting to `ahash`, and the call sites that take user input use `std::HashMap` explicitly.

**Verdict.** **`ahash` default; `std::HashMap` at trust boundaries.** Flips never.

**Confidence.** High. **Rank.** ★★

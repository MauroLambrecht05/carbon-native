# 03 — CPU Microarchitecture

> The instructions you write are not what executes. The CPU rewrites
> them into micro-ops, reorders them speculatively, predicts branches,
> prefetches data, and runs the result on a forest of execution units.
> Performance is the gap between your mental model and that machine,
> closed by understanding the machine.

## The pipeline in 30 seconds

A modern x86-64 core (Zen 4, Golden Cove, Apple Avalanche) runs roughly
this pipeline:

1. **Fetch** instructions from L1I (16–32 bytes per cycle).
2. **Decode** into micro-ops (μops). 4–6 wide.
3. **μop cache** (DSB on Intel) — keep recent decodes hot, bypass
   decode on hit. Sized 2k–4k μops per core.
4. **Rename** to physical registers, dispatch into the **reorder buffer
   (ROB)** of 256–630 entries. Out-of-order from here.
5. **Schedule** into ~12 execution ports (ALU, AGU, FP, vector, branch,
   load, store).
6. **Execute** with **bypass forwarding** between dependent μops in the
   same cycle.
7. **Retire** in program order.

Throughput numbers worth carrying:

- An L1 cache hit takes 4–5 cycles **but the CPU executes ~10
  independent instructions in those cycles in parallel.** So latency
  is not throughput.
- A correctly predicted branch is free.
- A mispredicted branch costs 15–20 cycles (full pipeline flush).
- An indirect branch with cold target is similar.
- A taken atomic op is ~20–30 cycles (LOCK prefix + cache line
  ownership).
- A cross-core cache line transfer is ~70–100 cycles.
- A TLB miss is 30–100+ cycles depending on page table walk.

## Branch prediction

The branch predictor maintains:

- **BTB** (Branch Target Buffer): maps PC→target for taken branches.
  Tens of thousands of entries.
- **Two-level history predictors** for direction (taken/not-taken).
- **Indirect branch predictor** (a separate, smaller BTB) for
  indirect calls/jumps where the target depends on a register.
- **RAS** (Return Address Stack): predicts `ret` based on matching
  `call`s.

What this means for code:

- **Hot conditionals should have a stable, predictable pattern.** If
  the branch is biased (95% taken), the predictor learns it.
- **Indirect calls are expensive when the target varies.** Function
  pointers, vtable dispatch, dynamic dispatch in JS, plugin command
  dispatch all suffer if many targets are seen.
- **`#[inline(always)]`** flattens indirect calls to direct ones; the
  predictor's job becomes trivial.
- **`#[cold]`** moves a branch to a different page so the icache
  doesn't waste lines on it.
- **`std::hint::unreachable_unchecked()`** asserts a branch is
  impossible; the optimizer drops the branch entirely.
- **`std::intrinsics::likely` / `unlikely`** and `core::intrinsics`
  cousins (currently unstable; use `std::hint::cold_path` on
  nightly): hints to LLVM about layout. Real, measurable on hot
  switch statements.

Carbon hot points:

- **JS bytecode dispatch.** QuickJS interprets bytecode by indirect
  branch on opcode. This is the worst case for indirect-branch
  prediction. The fix is **threaded code** (computed-goto): each
  opcode handler ends with a direct dispatch to the next opcode, which
  the predictor learns per-call-site. QuickJS already uses this on
  GCC/Clang via `-fcomputed-gotos`. Verify it's enabled in your build.
- **Plugin command dispatch.** A `match` over command IDs in Rust
  generates a jump table when dense; otherwise nested branches. Keep
  command IDs dense (a `u32` enum).
- **Layout / Taffy node-type dispatch.** Same.

## Indirect branches and BTB pressure

Each indirect call site only gets a small slice of the BTB. If your
program has thousands of indirect call sites (vtable-heavy OO-style
code), they evict each other. Symptoms: high `iTLB-load-misses` and
`branch-misses` in `perf stat`.

Mitigation:

- Prefer monomorphization (Rust default with generics) over `dyn Trait`
  in hot paths.
- Where `dyn Trait` is necessary (e.g., plugin objects), keep the
  number of types small or use enum dispatch.
- Avoid deep call stacks of `dyn` calls — the predictor can't see
  through them.

## Instruction cache vs data cache

L1I and L1D are separate; they don't compete. But:

- **Inlining bloats icache.** If you `#[inline(always)]` a function
  used 50 times, you have 50 copies in the icache. Use `#[inline]`
  (a hint) for everything; reserve `inline(always)` for genuine hot
  loops where the indirect-call cost dwarfs the duplication cost.
- **Loop unrolling is icache pressure.** A 4× unroll costs 4× the
  icache lines. Trades data throughput for icache footprint. The
  optimizer does this, sometimes wrongly. `#[inline(never)]` on a
  loop body to test.
- **Hot/cold splitting.** If a function has a hot path and a cold
  panic path, mark the panic side `#[cold]` so it lives on different
  pages. Already done by `Result` lowering in modern rustc, but worth
  knowing for your own code.

## Vectorization (SIMD)

SIMD is one instruction operating on multiple data lanes:

| ISA | Lanes (32-bit) | Year | Where |
|---|---|---|---|
| SSE4 | 4 | 2008 | every x86-64 |
| AVX2 | 8 | 2013 | every consumer x86 since Haswell (2013) |
| AVX-512 | 16 | 2017 | server Intel, recent AMD; not Apple |
| NEON | 4 | 2009 | every ARM64 |
| SVE / SVE2 | variable (128–2048b) | 2017+ | server ARM, Apple AMX (sort of) |
| RVV | variable | 2021+ | RISC-V |

For a desktop app:

- **SSE4 is the floor.** No tradeoff; use it always.
- **AVX2 is the practical mainstream.** Steam Hardware Survey shows
  >95% AVX2 support as of 2024. A `target-cpu=x86-64-v3` baseline
  build (which implies AVX2+BMI2+FMA) is reasonable for a new app.
- **AVX-512 is server-only**; chasing it on consumer hardware is not
  worth it.
- **NEON on Apple Silicon is everywhere.** Use it.
- **SVE/SVE2** matters for server ARM (Graviton); Apple does not
  expose it.

### Auto-vectorization

LLVM auto-vectorizes simple loops automatically when it can prove:

- the loop has known iteration count or simple bounds
- there is no aliasing (Rust's `&mut` makes this trivial)
- types and operations have SIMD instructions
- the loop is "rectangular" (uniform body, no early exit)

What kills auto-vectorization:

- conditional bodies (use blends instead of branches)
- function calls inside the loop (inline first)
- floating-point reductions without `-ffast-math` (LLVM is
  conservative with FP associativity; Rust is too)
- unaligned access of types whose vector instruction wants alignment
  (rare on modern arches)

### Manual SIMD

When auto-vec isn't enough:

- **`std::simd`** (portable_simd, nightly): cross-platform vectors,
  compiles to whatever the target supports. The right long-term
  answer; currently nightly-only.
- **`wide`** crate: stable, portable types. Good ergonomics.
- **`packed_simd_2`**: legacy.
- **Intrinsics** (`std::arch::x86_64::*`): exact control, ugly ergo.
  Use behind a `target_feature` cfg with a runtime dispatch.

### Carbon hot SIMD candidates

1. **Color premultiplication / unpremultiplication** in image decode.
   The natural 4-channel-per-pixel layout is SIMD-shaped.
2. **Path tessellation** (Skia internal; we don't write it but pick a
   Skia build with SIMD enabled).
3. **Layout arithmetic** (Taffy width/height/min/max). Less obvious
   win but possible.
4. **Bytecode argument decoding** (zigzag varint). Not SIMD-friendly
   per se; SWAR is sometimes a win.
5. **JSON / MessagePack parse.** simdjson and rmp-serde have SIMD
   paths; ensure they're on.

### Dynamic dispatch for SIMD

For a single binary that runs on many CPUs:

- Compile a baseline (SSE4 for x86, NEON for ARM).
- Add fat-binary support via `multiversion` crate or hand-rolled
  function pointers picked at startup based on `is_x86_feature_detected!`.
- Document the redistribution caveat: `target-cpu=native` builds are
  only for builds that target the same CPU.

## memcpy / memset specialization

Modern libcs use `rep movsb` on Intel CPUs with FSRM (Fast Short Rep
Move) — Ice Lake and later. AMD has had REP MOVSB fast since Zen 2.
Apple Silicon has special microcoded paths for cache-aligned bulk
copies.

What to know:

- **Glibc's `memcpy` is genuinely good.** Don't reimplement.
- **Rust's `core::ptr::copy_nonoverlapping`** lowers to `memcpy`
  intrinsic, which LLVM lowers to the right thing.
- **Vector-aligned source/dest helps.** If you're copying 64+ bytes,
  alignment to 16/32 helps avoid split loads.
- **For very small copies (<16 bytes), `memcpy` may still call into
  libc.** A `repr(transparent)` wrapper that's `Copy` is faster: the
  compiler emits a single MOV.

For Carbon's IPC frame copy and bytecode load: trust the compiler.

## Hardware prefetching

Modern CPUs have **stride prefetchers** that detect linear access
patterns and prefetch ahead. They handle:

- forward strided
- backward strided
- some indirect patterns (Intel "spatial pattern detector")

They do not handle:

- pointer-chasing through arbitrary memory
- random-access hash table walks
- tree walks where the next-pointer is unpredictable

For those, the only weapons are **layout** (pack into linear arrays;
SoA over AoS) and **software prefetch hints** via
`std::intrinsics::prefetch_read_data` (currently nightly).

Software prefetch is rarely a win. The CPU is usually smarter than
your hint, and a wrong hint pollutes the cache. Use only when:

1. You have a profile showing memory stalls.
2. You can prefetch ≥10 cycles before use (otherwise you're racing
   the hardware prefetcher).
3. You can validate with `perf stat -e cache-references,cache-misses`.

Likely Carbon places (only after profiling shows them):

- Walking the scene graph for hit-test (pointer-chasing).
- Walking the reactive subscription list during invalidation.
- Walking glyph cache buckets.

The fix is usually layout (linearize), not prefetch.

## Hyperthreading (SMT)

Two threads on one core share L1, L2, execution units, and the BTB.
For Carbon:

- **The render thread should run alone on a core.** Pin it; disable
  SMT siblings if the OS allows. On Linux: `sched_setaffinity` +
  `sysctl kernel.sched_smt_aware`. On macOS: thread time-constraint
  policy (see below) effectively reserves a core. On Windows: Quality-
  of-Service classes via `SetThreadInformation` with
  `ThreadPowerThrottling`.
- **Worker threads can share cores via SMT.** Workers are doing
  varied work; they tolerate cache contention.

## Spinlocks vs futexes vs adaptive

A spinlock loops on a CAS until the lock is free. A futex (Linux) /
`WaitOnAddress` (Windows) / `__ulock_wait` (macOS) hands the thread to
the scheduler when contention is detected.

- **Spin only** is wrong for >>µs holds; you burn a core.
- **Sleep only** is wrong for sub-µs holds; the syscall costs more
  than the wait.
- **Adaptive** is correct: spin for some bounded time, then sleep.
  This is what `parking_lot::Mutex` does. Use it.

For shared-data ring buffers (single-producer-single-consumer), no
lock at all is the right answer. See `06-ipc-and-plugin-boundary.md`.

## Lock-free data structures

| Structure | When | Crate |
|---|---|---|
| SPSC ring buffer | UI → render queue, audio | `rtrb`, `ringbuf` |
| MPSC ring buffer | many threads → one drainer (scheduler inbox) | `crossbeam-channel`, `flume` |
| MPMC ring buffer | task pool | `crossbeam-deque`, `concurrent-queue` |
| Lock-free hashmap | shared cache | `dashmap`, `flurry` |
| Atomic stack | LIFO pool | `crossbeam` |
| Skiplist | ordered, concurrent | `crossbeam-skiplist` |

Hazard pointers and epoch-based reclamation: needed when readers
walk pointer-chained structures concurrently with deallocation. Use
`crossbeam-epoch` (epoch) or `seize` (modern API). Hazard pointers in
Rust: `haphazard` crate.

For Carbon:

- **UI→render handoff:** SPSC ring buffer of frame commit messages.
- **Plugin-thread→scheduler:** MPSC channel.
- **Worker pool:** Tokio's runtime already provides this; don't
  rebuild it.
- **Plugin/capability table:** epoch-based, see chapter 6.

## io_uring / IOCP / kqueue

Async IO without a thread per request:

- **io_uring** (Linux 5.1+): SQ/CQ rings shared with the kernel. App
  pushes ops; kernel pops, executes, pushes results. Zero syscalls per
  op in steady state. Used by `tokio-uring` or directly via `io-uring`
  crate.
- **IOCP** (Windows): the original. Threadpool-driven. Used by Tokio
  and `mio` on Windows.
- **kqueue** (macOS/BSD): event-driven. Used by Tokio on macOS.

Tokio abstracts these. Use Tokio.

For Carbon's specific cases:

- **Asset reads from disk during render:** Tokio + a dedicated
  blocking-thread pool for file IO is fine. Mmap the asset bundle
  once at startup; subsequent "reads" are pointer arithmetic.
- **Plugin IPC:** if plugins are out-of-process (later), the ring
  buffer in shared memory is faster than any kernel-mediated path.
  In-process: direct call.
- **Network:** Tokio + `hyper`/`reqwest` (with `rustls`) is the
  default and is fine.

## Frame-aligned scheduling and the realtime trick

The UI thread wants to wake at vsync, do a fixed amount of work, and
sleep. Off-the-shelf preemptive scheduling can preempt it at the wrong
time, causing missed frames.

### Linux: SCHED_FIFO

`pthread_setschedparam` with `SCHED_FIFO` and a priority above 50.
Real-time priority. The thread runs until it yields. Risk: starve
other threads. Use only on the render thread.

Requires `CAP_SYS_NICE` or root. Most desktop apps cannot get this. The
fallback is `SCHED_OTHER` with `nice -10` and `chrt -i`.

### macOS: thread time-constraint policy

```c
thread_time_constraint_policy_data_t policy = {
    .period      = 16_667_000,  // ns per frame
    .computation = 4_000_000,   // ns of CPU we need
    .constraint  = 12_000_000,  // deadline
    .preemptible = TRUE,
};
thread_policy_set(thread, THREAD_TIME_CONSTRAINT_POLICY, ...);
```

The macOS scheduler will schedule the thread to meet its deadline. This
is the correct API for AV apps and the right one for Carbon's render
thread.

### Windows: MMCSS

`AvSetMmThreadCharacteristicsW(L"Pro Audio")` or `L"Games"`. Tells the
multimedia scheduler the thread is latency-sensitive. Inhibits some
power throttling and CPU parking. Use for the render thread.

### Carbon recommendation

Yes. The render thread should request the platform's best-available
scheduling treatment at startup, log if the request is denied, and
continue. Effort: S each platform; M total. Win: lower frame-time
variance, fewer dropped frames under load.

## Context switches

A context switch costs ~1–5µs raw plus the secondary cost of cold
caches/TLB. Pinning hot threads to cores reduces this. So does keeping
the thread count near the core count.

Carbon thread budget on a 4-core / 8-thread laptop:

- 1 UI thread (render)
- 1 engine thread (scheduler, plugin coordination)
- N worker threads (Tokio default = num_cpus)
- 1–2 plugin-blocking pool threads

Total ~6–10. The OS handles this.

## Recommendations, ranked

1. **Build with `target-cpu=x86-64-v3` baseline (or `native` for
   personal builds).** Free SIMD/BMI2 wins.
2. **Realtime / time-constraint policy on the render thread.** ~30%
   reduction in frame-time variance.
3. **Audit hot indirect calls — bytecode dispatch (already done in
   QuickJS), plugin dispatch, scene-graph walk.** Make them
   monomorphic or jump-tabled.
4. **Use `#[inline(always)]` only on bytecode dispatch arms,
   scheduler tick body, and the SPSC ring push/pop.** Audit elsewhere.
5. **Replace `std::sync::Mutex` with `parking_lot::Mutex`
   everywhere.** ~5× faster uncontended.
6. **Use `crossbeam-channel` for cross-thread queues, not Tokio
   channels in non-async code.** Faster, doesn't drag in async.
7. **CachePadded all atomics that share a struct with cold data.**
   Prevents false sharing.

What to defer:

- AVX-512 paths.
- Hand-rolled lock-free structures (use `crossbeam` until proven
  insufficient).
- Software prefetch (only after profiles show memory stalls).
- Custom thread-affinity logic (the OS does it OK; only intervene if
  measured).

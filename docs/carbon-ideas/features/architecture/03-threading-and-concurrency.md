# 03 — Threading and Concurrency

A UI runtime's threading shape determines tail latency. Get it wrong and you get janky 99.9% percentiles even when median is fine. Get it right and you have headroom to absorb bad-day workloads.

---

## D-025 — Executor topology

**Decision.** What is the shape of the async runtime running plugin tasks and IO?

**Options.**

- **Single multi-thread Tokio runtime, work-stealing.**
- **Two runtimes**: current-thread on UI thread, multi-thread for everything else.
- **N runtimes**, one per "domain" (one for IO, one for compute, one for plugins).
- **Custom executor on `mio` or `polling`.**

**Tradeoff matrix.**

| Option | Throughput | Latency under contention | Code complexity | Cancellation correctness |
|---|---|---|---|---|
| Single MT | ++ | + | ++ | + |
| Two (UI + worker) | ++ | ++ | + | ++ |
| N domains | + | ++ | − | − |
| Custom | depends | depends | −− | − |

**Deep dive.**

Tokio's multi-thread executor is a Chase-Lev work-stealing deque per worker plus a global injection queue. When a task is spawned, it goes onto the spawning worker's local queue. Other workers steal from it when their own queue is empty. The advantage of this is locality — a task is most likely to wake up on the worker that ran the future that produced its readiness — which keeps the L1 cache warm. The disadvantage is that *high-priority* work can sit behind low-priority work in the same queue, and *latency-sensitive* work (a frame timer firing) may wait for other tasks to yield.

The two-runtime split solves this by keeping the UI-adjacent runtime current-thread. Tasks on it never get stolen, never compete with plugin compute, and can be wrapped with `LocalSet` to use `!Send` types (the JS engine, the scheduler) without `Arc<Mutex>` overhead. Tasks that need to do heavy lifting are explicitly handed off via `tokio::spawn` to the worker runtime.

N runtimes is the "I read the Linux kernel uses CPU sets" approach. It adds inter-runtime channel hops, makes cancellation (which propagates via `JoinHandle` and `CancellationToken`) more complex, and rarely outperforms a well-tuned single MT runtime. The exception is when one domain can saturate the CPU and starve others — at which point real OS-level cgroup limits or thread priorities are the right tool, not runtime splitting.

**Verdict.** **Two runtimes: current-thread per UI thread, single shared multi-thread runtime for plugin/IO work.** Flips never for v1.

**Confidence.** High. **Rank.** ★★★★★

---

## D-026 — Channel library

**Decision.** Which channel implementation for cross-thread messaging?

**Options.** `std::sync::mpsc`, `crossbeam-channel`, `flume`, `tokio::sync::mpsc`, `kanal`.

**Tradeoff matrix.**

| Option | sync API | async API | SPSC fast path | MPMC | Throughput | Memory |
|---|---|---|---|---|---|---|
| std mpsc | + | − | − | − | + | + |
| crossbeam | ++ | − | ++ | ++ | ++ | + |
| flume | ++ | ++ | + | ++ | ++ | + |
| tokio mpsc | − | ++ | + | + (limited) | + | + |
| kanal | ++ | ++ | ++ | ++ | ++ | + |

**Deep dive.**

A channel is a hard problem. SPSC (single producer, single consumer) can be a lock-free ring buffer where `head` and `tail` are separately cache-lined atomic counters; loads and stores can be `Relaxed` with `Release/Acquire` fences only at the boundaries — `crossbeam-channel` and `kanal` both do this. MPMC (multi-producer, multi-consumer) requires either a Michael-Scott queue (lock-free linked list) or a bounded array with CAS-based slot reservation; both are an order of magnitude slower under contention.

For Carbon, the hot channel is *signal updates* from the worker pool to the UI thread. That is MPSC, async on the receiver, sync on the sender. `flume` handles this case cleanly with its blanket sync+async support. The `tokio::sync::mpsc` channel is fine but its bounded variant has a footgun: `send` is async, so a synchronous producer must use `try_send` and handle the full case explicitly. `kanal` is faster but newer and has had subtle bugs in the past.

The other hot channel is *frame events* between scheduler and renderer — SPSC by construction. `crossbeam-channel`'s array-based bounded SPSC is probably the fastest production-quality option.

**Verdict.** **`flume` for cross-thread MPSC and async-on-one-side, `crossbeam-channel` for SPSC ring buffers.** Flips if Tokio's mpsc grows feature parity.

**Confidence.** High. **Rank.** ★★★

---

## D-027 — UI thread shape

**Decision.** What does the UI thread do, and what does it never do?

**Options.**

- **Single UI thread, frame-aligned scheduler.**
- **UI thread that also runs plugin handlers.**
- **Two UI threads (main + paint).**

**Tradeoff matrix.**

| Option | Frame stability | Throughput | Pluggability | OS conformance |
|---|---|---|---|---|
| Single, frame-aligned | ++ | + | ++ | ++ |
| Mixed (UI + plugin) | −− | ++ | + | + |
| Two UI threads | + | + | − | − |

**Deep dive.**

The UI thread runs: (1) scheduler tick (drain pending signal updates, run effects, collect dirty nodes), (2) layout (measure + place), (3) paint (record Skia op-list), (4) submit to render thread. Anything else — plugin syscalls, file IO, network — is exiled to the worker pool. The reason: the OS gives you a vsync deadline (usually 16.67 ms or 6.94 ms), and missing it means a dropped frame. A single 5 ms `read(2)` on the UI thread eats most of that budget.

Frame-aligned scheduling means: signal writes from the worker pool do not immediately trigger effects on the UI thread. They land in a queue. At the start of the next frame tick, the UI thread drains the queue, dedupes (write-then-write is just the latest value), and runs effects in topological order. This collapses 60 redundant updates from a sysinfo plugin into one per frame.

The "two UI threads" approach (main + paint) splits scheduler from paint to absorb a slow paint into a separate thread. It is what Chromium does for compositor frames. The cost: scene-graph traversal on one thread and Skia recording on another need synchronization, and the win is small if your paint is fast (which it is when scene flattening at compile time is on the table for v2).

**Verdict.** **Single UI thread per window, frame-aligned scheduler.** Flips if Skia paint becomes a measured bottleneck — then split paint to compositor thread (v2).

**Confidence.** High. **Rank.** ★★★★★

---

## D-028 — Worker pool sizing

**Decision.** How many worker threads in the shared multi-thread runtime?

**Options.** `num_cpus()`; `num_cpus() - 1`; fixed (4, 8); user-configurable.

**Tradeoff matrix.**

| Option | CPU saturation | UI thread protection | Battery / thermals |
|---|---|---|---|
| num_cpus | ++ | − | − |
| num_cpus - 1 | + | + | + |
| Fixed 4 | − | ++ | ++ |
| Fixed 8 | + | + | + |

**Deep dive.**

A 24-core Threadripper running a Carbon app does not benefit from 24 worker threads — most plugin work is IO-bound, the JS engine is single-threaded per realm, and oversubscription causes the OS scheduler to context-switch threads off and back on, evicting cache. A reasonable default is `min(num_cpus - 1, 8)`: leave one core for the UI thread, cap at 8 because beyond that you waste energy on threads that idle.

Note: `num_cpus()` returns logical cores including SMT/hyperthreads. If the workload is FP-heavy (image decode, signal processing), physical cores matter more than logical. There is no portable "physical core" count in stdlib; `num_cpus::get_physical()` works on most platforms.

**Verdict.** **`min(num_cpus_logical() - 1, 8)`, configurable via env var.** Flips on battery-constrained mobile (cap at 4) and on dedicated workstation builds (uncap).

**Confidence.** Medium. **Rank.** ★★

---

## D-029 — Cancellation primitive

**Decision.** How is a long-running async task cancelled?

**Options.**

- **`tokio_util::CancellationToken`** (cooperative).
- **`AbortHandle`** (forces the future to drop).
- **Per-call channel** (signal cancellation manually).

**Tradeoff matrix.**

| Option | Composability | Polled-future cost | Correctness around resources |
|---|---|---|---|
| CancellationToken | ++ | + | ++ |
| AbortHandle | − | ++ | − (drops mid-await) |
| Manual channel | − | + | + |

**Deep dive.**

Cancellation in async Rust is cooperative: the task must reach an `.await` point and check whether it should bail out. `CancellationToken` provides a sharable, cloneable signal — children inherit, and `cancelled().await` resolves when the parent cancels. This composes cleanly across plugin call trees: a top-level "user cancelled this navigation" cancels every descendant in-flight.

`AbortHandle` is the nuclear option — it drops the future regardless of where it is. This is correct for purely-functional futures but breaks when the future holds a resource that requires explicit cleanup (an open transaction on a database, a half-written network message). Carbon's plugin SDK exposes `CancellationToken` as part of the `Call` context for exactly this reason — the plugin author sees the token, decides where to check it, and the SDK ensures handles are released on drop.

**Verdict.** **`CancellationToken`, threaded through `Call` context.** Flips never.

**Confidence.** High. **Rank.** ★★★

---

## D-030 — Blocking IO policy

**Decision.** Where do `read(2)`, `write(2)`, mutex-blocking, and CPU-heavy syscalls run?

**Options.**

- **`tokio::task::spawn_blocking`** (small dedicated pool).
- **OS threads spawned ad-hoc.**
- **Run on the worker pool** (let it block).

**Tradeoff matrix.**

| Option | Async pool health | Throughput | Memory |
|---|---|---|---|
| spawn_blocking | ++ | + | + |
| ad-hoc threads | − (unbounded) | + | −− |
| on worker | −− (starves async) | n/a | + |

**Deep dive.**

The work-stealing executor assumes every task yields cooperatively. A `read(2)` on a slow disk can block for 100 ms. If that runs on a worker thread, that worker is unavailable to steal until the call returns. Saturate all workers and the executor wedges. Tokio's `spawn_blocking` is a separate, expandable pool (default max 512 threads) used precisely for this. The function returns a `JoinHandle<T>` that integrates with async/await.

The discipline is: **never block on the worker pool**. Filesystem walks, sysinfo queries, anything that calls into a sync C API — all `spawn_blocking`. The plugin SDK should make this the path of least resistance. Carbon's SDK already mandates this in `docs/09-threading-model.md`.

For Linux specifically, `io_uring` makes most "blocking IO" actually non-blocking (the kernel does the work, the app gets a notification on completion). On Linux, `tokio-uring` lets you submit reads/writes without the spawn_blocking hop. Worth doing for high-IO plugins; can be feature-gated.

**Verdict.** **`spawn_blocking` on a small bounded pool. `tokio-uring` opt-in on Linux.** Flips never.

**Confidence.** High. **Rank.** ★★★

# 01 — Scheduler and Reactivity

## A. Frame-batched cross-thread scheduler

**Problem.** Char's reactive graph is mutated from at least three places:
the JS UI thread (user interactions, derived state), the engine thread
(plugin signals delivered via `native signal`), and worker threads
(`worker fn` results). If every mutation independently schedules a
re-render, the engine thread thrashes; if mutations are coalesced naively
on a timer, latency for user input suffers. The scheduler must batch by
frame, respect priority, and keep the JS thread idle when nothing visible
changes.

**Prior art.**
- *Flutter* runs a single `SchedulerBinding` with phases (transient
  callbacks, microtasks, animation, build, layout, paint) driven off the
  vsync. Cross-isolate work uses `compute()` and isolates with explicit
  message ports.
- *SwiftUI* uses `Transaction` and `withAnimation` to bundle changes; the
  underlying `AttributeGraph` deduplicates by node identity and runs on
  the main run loop.
- *React 18* concurrent renderer with priority lanes (sync, default,
  transition, idle). `flushSync` for forced commits.
- *Solid* batches synchronously inside `batch()` and effects within a
  single tick; cross-thread is not a Solid concern.
- *Compose* uses the `Recomposer` keyed off `withFrameNanos` from
  `MonotonicFrameClock`.

**Options.**
1. *Single-threaded scheduler with cross-thread inboxes.* Each non-UI
   thread posts mutations to a lock-free MPSC queue; the UI scheduler
   drains the queue at frame start. Simple, predictable; hard ceiling on
   throughput equal to the UI thread's drain rate.
2. *Two-tier scheduler — UI loop + engine loop.* Engine collects plugin
   signals, dedupes by signal id, ships a snapshot per vsync. The UI
   scheduler treats each frame's snapshot as one batch. More moving parts
   but isolates plugin-side back-pressure from JS.
3. *Lane-based priorities a la React 18.* User input is sync, plugin
   updates default, derived/animation in transition lane. Buys
   responsiveness under load; buys complexity even when not under load.

**Recommendation.** Start with option 2 (two-tier with per-vsync
snapshot) because it matches the engine-per-window architecture
discussed in 06 and avoids JS-thread contention. Add lane priority later
only if measurements demand it.

**Open questions.**
- Vsync source on Windows when the window is occluded — fall back to
  a timer or stop scheduling entirely?
- Are user-driven JS mutations also queued, or applied synchronously and
  reconciled on the next frame? (Solid users will expect synchronous.)
- Where does `requestAnimationFrame`-equivalent live? Probably the
  scheduler's `onFrame(cb)` hook.

**Effort.** L (skeleton M, full priority/back-pressure another M).

## B. Layout-aware reactivity

**Problem.** Taffy computes layout in the engine. A reactive update that
changes a flex-basis triggers a new layout pass, which can change the
size of unrelated nodes, which can trigger more effects. Solid has no
notion of layout; Char must, otherwise layout thrash is invisible to
the developer and the scheduler.

**Prior art.**
- *SwiftUI* makes geometry observable via `GeometryReader` and
  preference keys; layout dependencies form a separate pass in
  `AttributeGraph`.
- *Compose* `LayoutModifier` and `SubcomposeLayout` allow content to
  read measurements; the snapshot system tracks reads.
- *Yoga / Taffy* by themselves are imperative; nothing tracks who reads
  the computed result.

**Options.**
1. *Layout signals as first-class.* Every layout-computed property
   (`width`, `x`, etc.) is a derived signal in the same graph as user
   signals. Reads are tracked, writes (from Taffy) trigger downstream
   effects. Cleanest; potentially expensive for trees with thousands of
   nodes if we materialize a signal per node-property pair.
2. *Coarse layout-version signal per subtree.* One signal bumped after
   every layout pass touching the subtree; consumers re-read what they
   need. Cheap; loses fine-grained invalidation.
3. *Two-pass commit.* Reactivity computes the desired tree, layout runs,
   then a second pass dispatches "post-layout" effects. Mirrors React's
   layout effect; simpler mental model; gives up fine dependency edges.

**Recommendation.** Hybrid — option 3 as the public model
(`postLayoutEffect(fn)` API), with option 1 used internally for the
specific signals (`measuredSize`, `screenRect`) that components
explicitly opt into. Avoid materializing a signal per layout property
for every node.

**Open questions.**
- Does `draw {}` count as a layout consumer? It draws into a region
  whose size came from layout — so yes, but we want to avoid invalidating
  the whole draw list when only the position changed.
- How does this interact with `worker fn`? Layout cannot run on a
  worker; results posted from a worker arrive after the layout for the
  current frame is locked.

**Effort.** M for option 3 + minimal option 1; L for full integration.

## C. Batched FFI / IPC coalescing

**Problem.** Each `native fn` call crosses a JS-Rust boundary and, in the
multi-process model, possibly a process boundary. A loop that calls
`fs.read` 100 times costs 100 boundary transitions even though they
could be one batched request. The DSL README claims the compiler can
"batch consecutive native calls on the same tick into a single IPC
roundtrip" — that promise needs to be cashed.

**Prior art.**
- *Tauri* IPC v2 uses a single message channel with command IDs;
  batching is the app's responsibility.
- *Electron* `ipcRenderer.invoke` is per-call; coalescing is manual.
- *React Native* used a "batched bridge" historically — coalesce all JS
  -> native calls per frame into a single message — and abandoned it in
  the new architecture (JSI) in favor of synchronous calls.
- *gRPC streaming* gives the throughput pattern at the cost of latency
  and complexity.

**Options.**
1. *Static analysis at Babel time.* Detect calls inside the same
   synchronous block, fuse them into `batch.invoke([...])`. Predictable,
   zero runtime cost; misses dynamic patterns like `for (const x of xs)
   await fn(x)`.
2. *Dynamic queue with per-tick flush.* Every `native fn` enqueues, the
   scheduler flushes once per microtask or per frame. Catches all
   patterns; adds latency proportional to the flush interval.
3. *Hybrid — opt-in by call site.* Functions marked `batched` (or in
   `batch { }` block at DSL level) go through the queue; everything else
   is synchronous. Predictable for the developer; requires manual
   labeling.

**Recommendation.** Option 2 as the default with a 0ms (microtask)
flush, plus an escape hatch (`nativeSync.foo(...)`) for cases where the
caller needs the answer in the same tick. Static analysis (option 1) can
piggyback later as an optimization that removes the queue overhead when
the call site is provably independent.

**Tradeoff explicit.** Microtask flush adds typically <1ms latency to
any single FFI call; in exchange the same code that calls `fs.read` 100
times in a loop pays one boundary transition. For interactive use cases
that's the right tradeoff; for tight render-loop cases (a draw block
calling into native each frame) the sync escape hatch matters.

**Comparison summary table.**

| System | Batching | Cross-thread | Layout in graph |
|---|---|---|---|
| Flutter | manual via `compute` | isolates + ports | no (separate phase) |
| SwiftUI | `Transaction` | main-actor only | yes (preferences) |
| React 18 | lanes | no (single thread) | layout effect |
| Solid | `batch()` | n/a | n/a |
| Compose | `Recomposer` per frame | snapshot system | yes (`SubcomposeLayout`) |
| **Char (proposed)** | per-vsync snapshot | engine inbox + UI loop | yes (`postLayoutEffect`) |

**Open questions.**
- Should batched FFI preserve order? Most filesystem operations are
  order-sensitive; mathematical pure functions are not. Probably
  sequence per-plugin and parallelize across plugins.
- Backpressure when the queue grows — drop, block, error?

**Effort.** Static path S; dynamic queue M; hybrid + ordering M-L.

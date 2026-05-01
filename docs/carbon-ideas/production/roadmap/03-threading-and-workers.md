# 03 — Threading and `worker fn`

## A. `worker fn` semantics

**Problem.** The DSL declares `worker fn heavy() { ... }` "scheduled on
engine thread; UI thread stays responsive." The README leaves open
whether the function runs on a dedicated worker pool, the engine's main
thread, or a transient task. The choice affects latency, ordering and
cancellation guarantees, all of which leak into user-visible behavior.

**Prior art.**
- *Web Workers* — separate JS realm, message-passing, structured clone.
  Cleanest isolation; high cost per message.
- *Tauri commands* — async Rust functions on a Tokio runtime. Each call
  is a Future; state shared via `State<T>` with locks.
- *Flutter isolates* — separate Dart heap; `compute()` for one-shot,
  long-running isolates for persistent workers.
- *Rust `tokio::spawn` / `rayon`* — task vs data parallelism, both
  share memory through `Arc`/`Mutex`.

**Options.**
1. *One Rust async runtime, every `worker fn` is a tokio task.* No JS
   realm in the worker. Calls into JS must come back over a channel.
   Simplest; the function is plain Rust; closures over JS state are
   illegal at the type level.
2. *Worker = a JS realm in another thread.* A `worker fn` body actually
   runs JS on a second isolate; structured clone for arguments.
   Preserves "feels like JS"; expensive boundary; significantly more
   complex runtime.
3. *Hybrid — `worker fn` body is JS, but pure-Rust subset detected at
   compile time runs as Rust.* Babel inspects the body; if it only
   touches plain values and `native fn` calls, generate Rust. Otherwise
   use a JS isolate. Best perf when applicable; complex to specify.

**Recommendation.** Option 1. The DSL already separates "JS code" from
"native fn calls"; a `worker fn` is naturally a sequencer of native
calls. Limiting workers to native + plain values is a productive
constraint that aligns with the rest of the design (`@needs`, batched
FFI). Revisit option 3 only if profiling shows the JS boundary as the
bottleneck.

**Effort.** M.

## B. Shared memory vs message passing

**Problem.** Workers must read inputs and produce outputs. The
performance-friendly path is `Arc<T>` — one heap, multiple readers.
The safety-friendly path is structured clone — values are deep-copied
into the worker. Audio/video/large-buffer use cases want the former;
script-style use cases want the latter.

**Prior art.**
- *Web*: `SharedArrayBuffer` for shared memory (with COOP/COEP); plain
  postMessage with structured clone for everything else; `Transferable`
  for moves.
- *Tauri*: `tauri::State` is `Arc<Mutex<T>>` — shared memory by default.
- *Erlang/Elixir*: messages only. No shared state. Famous for it.

**Options.**
1. *Messages only.* `worker fn` arguments and return are structured-
   cloned. Predictable, slow for large data.
2. *Transferables for buffers.* Arguments cloned by default; explicit
   `transfer(buf)` moves ownership. Mirrors web platform.
3. *Shared, refcount-tracked native handles.* Plugins return handles
   (the `using` keyword); handles are `Arc` in Rust, opaque on the JS
   side. Workers can take handles as args without copy.

**Recommendation.** All three, layered. Option 1 is the default; option
2 is the perf escape hatch for raw buffers; option 3 is already in the
DSL (`using handle = ...`) and naturally extends across worker
boundaries since handles are reference-counted in Rust.

**Effort.** M for options 1+3; option 2 adds S.

## C. Structured clone

**Problem.** The web's `structuredClone` covers most JS types but not
functions, DOM nodes, classes-with-prototype. Char must define which
values cross worker boundaries.

**Options.**
1. *Match the web spec exactly.* Maximum compatibility with developer
   intuition; rejects everything the web rejects.
2. *Subset for performance.* Plain objects, arrays, typed arrays, dates,
   maps, sets, error objects. Reject anything else with a clear error.
3. *Plus protocol — types from `plugin.toml` cross via codecs.* If a
   value's type is declared in a plugin manifest, use the manifest's
   serializer (probably bincode/postcard). Fast path for typed values.

**Recommendation.** Start with option 2; layer option 3 as a perf
optimization once `plugin.toml` types stabilize.

**Effort.** S for option 2. M for option 3.

## D. Signal visibility across worker boundary

**Problem.** Reactivity is the whole point of Char. If a worker cannot
participate in the reactive graph, workers become a closed box. If
workers do participate, the graph crosses threads, which means
synchronization, which means contention.

**Prior art.**
- *Flutter* isolates do not share reactivity; results are sent back
  via ports.
- *RxJava* / *Project Reactor* schedule observables on different
  threads but the subscription graph is single-process and locked.
- *SignalDB / Riverpod* on Flutter — central store with isolate-aware
  subscriptions.

**Options.**
1. *No reactivity in workers.* A worker is a one-shot or streaming
   computation; it produces values; the UI thread receives those values
   into a normal signal. Simplest.
2. *Per-worker reactive graph + bridge signals.* Each worker has its
   own `signal/derive/effect`. A `bridgeSignal(name)` is shared;
   updates flow both ways. Powerful; deadlock-prone.
3. *Read-only signal projections.* A worker can read UI signals
   (snapshot per frame, no subscription back) and write to specific
   "outbox" signals consumed by the UI. Asymmetric; deadlock-free by
   construction.

**Recommendation.** Option 3. The asymmetry matches the actual use
cases — workers compute things based on UI state, UI displays the
result. Two-way bridges are tempting but are how every shared-state
threading model has gone wrong.

**Open questions.**
- Snapshot-on-frame vs snapshot-on-call for worker-side reads of UI
  signals? On-call is simpler but means workers see torn state if
  they read multiple signals.
- Cancellation: when the UI scope tears down, do in-flight worker
  computations get canceled? Probably yes via cooperative
  `CancellationToken`.

**Effort.** Option 1 is S. Option 3 is L (interaction with scheduler).

## E. Comparison summary

| Runtime | Worker model | Shared mem | Reactive across boundary |
|---|---|---|---|
| Web | Worker + postMessage | `SharedArrayBuffer` | no |
| Tauri | Tokio task | `Arc<State>` | n/a |
| Flutter | Isolate | none | no |
| **Char (proposed)** | Tokio task, native-only | handles + buffers | one-way reads |

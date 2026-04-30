# 06 — Reactivity and Scheduling

The reactivity layer decides what re-renders, when, and in what order. It is also the thing that the rest of the system measures *against* when looking for bugs ("did the signal fire?", "did the effect run?"). Get its semantics crisp and the rest follows.

---

## D-051 — Reactivity model

**Decision.** What is the core reactivity primitive?

**Options.**

- **Fine-grained signals** (Solid, Vue's `ref`, MobX, Recoil).
- **Virtual DOM diffing** (React).
- **Immediate mode** (egui).
- **Streams (RxJS-style observables).**
- **Compose-style snapshot state.**

**Tradeoff matrix.**

| Option | Update cost | Memory | Authoring familiarity | Composition | Time-travel debug |
|---|---|---|---|---|---|
| Fine-grained signals | ++ | + | + | + | + |
| VDOM | − | − | ++ (React) | + | + |
| Immediate mode | + | ++ | + | − | − |
| Observables | + | + | − | ++ | + |
| Snapshot state | + | + | + | + | ++ |

**Deep dive.**

A signal is a cell with a value, a list of subscribers, and (optionally) a list of dependencies. Reading a signal in a reactive context records "this scope depends on this signal". Writing a signal walks the subscriber list and re-runs each scope. The cost of an update is proportional to the *actual subscribers*, not to the size of the tree. A 5000-component view with one changing counter pays roughly 5 instructions for the counter update.

VDOM diffing recomputes a virtual tree, diffs against the previous, and applies a patch. The cost is O(n) in tree size on every update — even if React's heuristics keep the constant small, you cannot beat "do nothing" for unchanged subtrees. React's improvements (`memo`, `useMemo`, `Suspense`) are workarounds for the foundational cost.

Compose's snapshot state is a clever middle: a `MutableState` reads pin to a snapshot; writes happen in a transaction that produces a new snapshot; recomposition runs only for readers whose snapshot dependencies changed. It's signal-shaped under the hood with a slightly different surface; performance is comparable.

For Carbon, fine-grained signals are the right primitive because the framework owns the scene graph: a signal write maps directly to a node mutation, no diff in between. Solid's track record proves the model works at scale, and Carbon's "Char" framework continues this legacy with adjustments for layout-as-dependency and frame-batching.

**Verdict.** **Fine-grained signals, Solid-derived API.** Flips never.

**Confidence.** High. **Rank.** ★★★★★

---

## D-052 — Dependency tracking

**Decision.** How does a derivation know what it depends on?

**Options.**

- **Push (subscriber lists, signal-driven update propagation).**
- **Pull (lazy evaluation, eager invalidation on read).**
- **Hybrid (push invalidation, pull recomputation).**

**Tradeoff matrix.**

| Option | Glitch resistance | Idle cost | Wasted recomputes | Code complexity |
|---|---|---|---|---|
| Pure push | − (glitches possible) | ++ | + | + |
| Pure pull | ++ | + | − | + |
| Hybrid | ++ | + | ++ | − |

**Deep dive.**

Pure push: a write fires "you're invalid" *and* "here's the new value" up the subscriber chain. Fast but glitchy: if A depends on B and C, and a single update changes both B and C, A may see an inconsistent intermediate (B updated, C not yet) and produce a wrong value before being corrected. Solid solves this with a topological scheduler that batches writes within a tick and runs subscribers in dependency order.

Pure pull: a write only marks dependents as dirty. On next read, the value is recomputed from sources. Glitch-free but expensive: every read can trigger a transitive recomputation.

The dominant pattern (Solid, Vue 3, Svelte 5 runes, MobX): **push the invalidation, pull the value**. A write marks dependents as `stale`. Readers, on access, see `stale` and recompute by pulling from sources, marking themselves `clean` and storing the new value. This gives glitch freedom without recomputing everything; only nodes that are actually read get updated. The combination is sometimes called "push-pull" reactivity.

**Verdict.** **Push invalidation, pull value (Solid pattern). Topological scheduler within a tick.** Flips never.

**Confidence.** High. **Rank.** ★★★★

---

## D-053 — Effect scheduling

**Decision.** When does an effect run after its dependency changes?

**Options.**

- **Synchronous (immediately on the writing thread).**
- **Microtask (queued, drained at end of current task).**
- **Frame-aligned (drained at frame tick).**
- **Idle (drained when the scheduler has spare time).**
- **Tiered: microtask for state effects, frame for paint effects.**

**Tradeoff matrix.**

| Option | Latency | Coalescing | Predictability | Frame stability |
|---|---|---|---|---|
| Sync | ++ | none | + | − |
| Microtask | + | per-task | ++ | + |
| Frame | − | per-frame | ++ | ++ |
| Idle | −− | aggressive | − | ++ |
| Tiered | + | smart | ++ | ++ |

**Deep dive.**

If a button click writes 5 signals in sequence, sync effects run 5 times — once per write — and the work compounds quadratically if effects also write signals. Microtask scheduling (queue effects, run them after the current synchronous code finishes) collapses N writes to one effect run, which is the basis of Solid's `batch()` and React's batching.

For UI work specifically, frame-aligned effects are even better. A signal updated 60 times per second from a sysinfo plugin should run its effect once per frame, not 60 times. The scheduler holds pending effects in a queue, deduplicates them by identity (effects with identical scope+source coalesce), and drains the queue at frame start (or at vsync wake-up) before layout and paint.

For non-UI effects (a logging side-effect, a network request), microtask is correct — the user does not want to wait a frame for their network call to start. So the right shape is **tiered**: state-only effects (microtask), DOM/scene-graph mutating effects (frame-aligned), background effects (idle).

Carbon's Char framework explicitly documents this in `framework/README.md`: "frame-batched", "per-frame, per-pass, per-component scopes". The implementation needs the scheduler's tick logic to know which queue to drain when.

**Verdict.** **Tiered: microtask for state, frame for paint, idle for opportunistic work.** Flips never.

**Confidence.** High. **Rank.** ★★★★

---

## D-054 — Cross-thread signals

**Decision.** How do signals fired from worker threads reach the UI thread?

**Options.**

- **Direct call (with mutex).**
- **MPSC channel, drained on UI tick.**
- **Coalesced ring buffer with versioned slots.**
- **Atomic snapshot, polled on tick.**

**Tradeoff matrix.**

| Option | Update latency | UI thread CPU | Coalescing | Memory safety |
|---|---|---|---|---|
| Direct (mutex) | + | + | none | tricky (deadlock risk) |
| MPSC channel | + | + | per-tick | ++ |
| Ring buffer | ++ | + | per-tick | + |
| Atomic snapshot | + | ++ | implicit | + |

**Deep dive.**

The plugin signal pattern: a sysinfo plugin samples CPU every 100 ms and writes a `native signal cpu = 0.42`. The UI subscriber needs to see the latest value at frame time. The naive path — plugin thread directly invokes UI subscribers — is wrong because UI thread state (the signal subscribers, the scheduler queue) is not thread-safe.

The right shape: the plugin thread writes to an `Arc<AtomicU64>` (for primitives) or to a per-signal `Mutex<T>` (for compound values), then sends a "this signal updated" notification to the UI thread's MPSC queue. The notification is just the signal ID. On UI tick, the scheduler drains the queue, dedupes by ID (60 notifications for the same signal collapse to one), and walks the subscriber list with the latest atomic value. This collapses 60 ticks/sec to one and keeps the UI thread idle when the data is stable.

For the very-high-rate case (audio streams, gesture recognizers), a ring buffer with overwrite-on-full semantics is better — the UI cares about the latest value, not the history. The plugin writes into the ring's tail; the UI reads from the head; if the UI fell behind, the plugin's write can lap the head and the UI sees the latest with no buffer growth.

**Verdict.** **MPSC notification queue + atomic value cell per signal. Ring buffer for high-rate streams.** Flips never.

**Confidence.** Medium. **Rank.** ★★★★

---

## D-055 — Persistent computation graph

**Decision.** Recreate the reactive graph each render, or keep it across renders?

**Options.**

- **Persistent graph; rebuild only on structural change.**
- **Per-render rebuild (React's hooks dependency arrays).**
- **Hybrid (component-scoped persistence).**

**Tradeoff matrix.**

| Option | Update cost | Memory | Author surprise factor | Static analysis |
|---|---|---|---|---|
| Persistent | ++ | − | + | + |
| Per-render | − | + | + | ++ |
| Hybrid | + | + | + | + |

**Deep dive.**

Solid's mental model is *the reactive graph is the program*. Components run once at mount; their reactive primitives (signals, memos, effects) live for the component's lifetime; updates propagate through the graph without re-running component bodies. This is fundamentally different from React, where every render runs the function body again and hooks reconstruct dependencies via the `[deps]` array.

The persistent-graph cost is one-time — at mount you build derivation/effect nodes, allocate subscriber arrays. The per-update cost is just the propagation. The per-render cost (React) is rebuilding the dependency lists every time, which scales with component count.

Carbon's Char preserves Solid's persistent semantics. The interesting addition: layout dependencies become first-class signal dependencies. When a node's children change size, that's a layout signal write, and any effect that reads `node.measuredHeight` re-runs.

**Verdict.** **Persistent reactive graph; layout state as signals.** Flips never.

**Confidence.** Medium. **Rank.** ★★★

---

## D-056 — Memo cache

**Decision.** How are memoized derivations cached and invalidated?

**Options.**

- **Per-derivation cell (Solid's `createMemo`): one slot, last value.**
- **LRU cache on inputs (computed property cache).**
- **No cache; always recompute.**

**Tradeoff matrix.**

| Option | Memory | Hit rate | Invalidation correctness |
|---|---|---|---|
| Per-derivation slot | ++ | ++ for stable inputs | ++ |
| LRU on inputs | − | ++ for varying inputs | + |
| None | ++ | n/a | ++ |

**Deep dive.**

The Solid pattern: a memo holds (value, sources, version). On read, check whether any source's version changed since last computed; if not, return cached. If yes, recompute. This is single-slot but exploits the fact that derivations usually don't have wildly varying inputs.

LRU on input keys is for memoizing pure functions of arbitrary inputs (a `useMemo(() => expensive(a, b), [a, b])` where `(a, b)` repeats). React supports this implicitly. For Carbon, input-keyed memos are an opt-in pattern (`createMemoLRU(fn, capacity)`) since they are rarely needed and have a measurable memory cost.

**Verdict.** **Per-derivation slot default; LRU as an opt-in primitive.** Flips never.

**Confidence.** High. **Rank.** ★★

---

## D-057 — Async derivations

**Decision.** How does a reactive system represent in-flight async results?

**Options.**

- **`createResource` with Suspense fallback.**
- **Three-state value: `Loading | Ready(T) | Error`.**
- **Promises in signal cells (auto-resolve).**

**Tradeoff matrix.**

| Option | Author ergonomics | Race-condition correctness | Type clarity |
|---|---|---|---|
| Suspense | ++ | ++ | + |
| Three-state | + | + | ++ |
| Promises in cells | + | − | − |

**Deep dive.**

Async derivations are tricky because the source of an async computation may change while the in-flight request is outstanding. The naive pattern (write the resolved value into the signal) hits the "stale resolution wins" race: an early request resolves after a later one. Solid's `createResource` tracks the latest invocation and discards stale resolutions; pair with `Suspense` to render a fallback while loading and an error boundary on rejection.

The three-state explicit value (`Loading | Ready(T) | Error`) is more honest about the type but pushes the conditional rendering to every consumer. Suspense centralizes the "what to render while waiting" choice.

**Verdict.** **Suspense for UI; explicit state-enum for non-UI consumers.** Flips never.

**Confidence.** Medium. **Rank.** ★★

---

## D-058 — Selector pattern

**Decision.** How to derive an equality-stable narrow value from a wider state?

**Options.**

- **Built-in `selector(fn)` that returns a memo with `Object.is` equality.**
- **Manual `createMemo` with custom equality.**
- **Reselect-style external library.**

**Tradeoff matrix.**

| Option | Performance | Authoring overhead | Discoverability |
|---|---|---|---|
| Built-in | ++ | ++ | ++ |
| Manual | + | − | + |
| External lib | + | + | + |

**Deep dive.**

A selector exists because the canonical pattern in any state-tree app is "render *this* part of *that* big store". Without selector semantics, every state change re-runs every consumer. With them, only consumers whose selected slice actually changed re-run. Solid's `createMemo` does this naturally because subscribers compare to last-known via `Object.is`.

Carbon's Char should ship a `selector(source, projection)` primitive that combines a memo with shallow equality, so the common pattern is one call instead of three.

**Verdict.** **Built-in `selector` primitive on top of memo.** Flips never.

**Confidence.** High. **Rank.** ★★

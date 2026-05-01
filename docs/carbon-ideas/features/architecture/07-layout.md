# 07 — Layout

Layout is the function from `(scene-graph, constraints)` to `(positions, sizes)`. It runs every frame for every potentially-affected node. Its choice of algorithm and threading model is load-bearing for both perf and authoring ergonomics.

---

## D-060 — Layout engine

**Decision.** Which layout engine?

**Options.**

- **Taffy** (pure-Rust, Flexbox + Grid + Block).
- **Yoga** (Facebook's C++ Flexbox; mature, used by RN).
- **Stretch** (Mozilla, deprecated).
- **Custom flex/grid implementation.**
- **Cassowary constraint solver** (`cassowary-rs`).

**Tradeoff matrix.**

| Option | Algorithm coverage | Perf | Pure-Rust | Maintenance momentum |
|---|---|---|---|---|
| Taffy | flex+grid+block | ++ | ++ | ++ |
| Yoga | flex only (recently grid) | + | − (FFI) | + |
| Stretch | flex | + | ++ | dead |
| Custom | whatever you build | depends | ++ | n/a |
| Cassowary | constraint | + | ++ | + |

**Deep dive.**

Taffy is the pure-Rust descendant of Stretch, maintained by the Dioxus team and used by Bevy, Dioxus, Iced, and Vello. It implements Flexbox, CSS Grid, and Block layout with caching and is actively developed. Its perf is competitive with Yoga on most benchmarks and superior on Grid (Yoga's Grid is newer and less optimized).

Yoga is mature but pulls C++ via FFI, has smaller Rust binding ergonomics, and lags on Grid. Carbon picking Yoga would gain "battle-tested at React Native scale" but lose pure-Rust hygiene and Grid quality.

Custom layout is reasonable if you have a constrained UI vocabulary (a game UI, a fixed dashboard) but Carbon's TS/TSX surface is general-purpose; users will expect Flexbox + Grid mental models. Reimplementing CSS layout correctly is a multi-year undertaking with no payoff.

Cassowary is a *constraint solver* used by AutoLayout (iOS) and several scripted UIs (Pythonista, Tk). It expresses layout as a set of equalities and inequalities and solves them with the simplex method. It is more expressive than Flexbox (you can say "this view's right edge equals that view's left edge minus 8") but is overkill for 95% of UIs and slower per-frame than Flexbox. Carbon could expose constraint-style relations as an *advanced* primitive in v2, on top of Taffy.

**Verdict.** **Taffy.** Flips only if Yoga's Grid catches up dramatically.

**Confidence.** High. **Rank.** ★★★★

---

## D-061 — Layout threading

**Decision.** Where does layout run?

**Options.**

- **Same thread as scheduler (UI thread).**
- **Background thread, results merged.**
- **Hybrid: small trees inline, big trees off-thread.**

**Tradeoff matrix.**

| Option | Frame latency for small trees | Frame latency for big trees | Code complexity |
|---|---|---|---|
| Inline | ++ | − | ++ |
| Off-thread | + | ++ | − |
| Hybrid | ++ | + | − |

**Deep dive.**

Layout for a 100-node tree finishes in microseconds; running it on the UI thread is fine. Layout for a 10,000-node tree (a Slack-sized app, virtualized list expanded) can hit milliseconds; running it on the UI thread means missed frames during heavy structural changes.

The hybrid pattern: layout incrementally on the UI thread for typical changes (single-node mutation, small-subtree updates); spawn an off-thread layout pass for "big change detected" events (initial mount, virtualization viewport change). The challenge is the merge: while the off-thread pass is running, the scene graph might mutate, and the merged result must reconcile.

Practical mitigation: run layout for the visible viewport synchronously and pre-compute layout for off-screen content lazily. Virtualized lists give you this for free (only visible items are realized). Most non-virtualized apps don't have layout-throughput problems in practice.

**Verdict.** **Inline on UI thread for v1; off-thread layout for "big change" events in v2.** Flips if telemetry shows layout-induced jank.

**Confidence.** Medium. **Rank.** ★★★

---

## D-062 — Layout caching

**Decision.** Cache measure results across frames?

**Options.**

- **Per-node cache keyed by `(constraint, content-version)`.**
- **No cache; recompute every layout pass.**
- **Whole-tree memoization.**

**Tradeoff matrix.**

| Option | Wasted measure work | Cache invalidation correctness | Memory |
|---|---|---|---|
| Per-node | ++ | + | + |
| None | −− | ++ | ++ |
| Whole-tree | + | − (false invalidations) | − |

**Deep dive.**

Taffy already caches measurements per node keyed by the constraint passed in (the `available_space` and `parent_size`). When a node's content didn't change and the parent's constraint didn't change, the cached measurement is reused. This is what makes incremental layout cheap — most nodes' measurements are stable across frames.

The cache invalidation rule: any signal write that affects a node's *intrinsic* size (its text content, its image size, its style) marks the cache dirty. The reactivity system can ensure this by treating the layout cache as a signal subscriber.

**Verdict.** **Taffy's per-node cache, integrated with reactivity invalidation.** Flips never.

**Confidence.** High. **Rank.** ★★★

---

## D-063 — Layout dependency tracking

**Decision.** Are layout values (measured size, position) reactive?

**Options.**

- **Yes, layout values are signals.**
- **No, layout is opaque to reactivity.**
- **Opt-in: a `useMeasured` hook that creates a signal on demand.**

**Tradeoff matrix.**

| Option | Author ergonomics for layout-dependent code | Update cost | Reactive-system complexity |
|---|---|---|---|
| Always signals | ++ | + | − |
| Opaque | − | ++ | ++ |
| Opt-in | + | ++ | + |

**Deep dive.**

A common UI pattern: "if this text overflows, show a tooltip on hover" or "size this child to match its sibling". Without layout-as-signals, the user manually wires `ResizeObserver`-style callbacks. With layout-as-signals, the user writes `if (textNode.measuredWidth > containerWidth) { ... }` and it Just Works because the framework re-runs the effect when measurements change.

The cost of always-on is that every layout pass produces signal writes that fan out, and effects that depend on measurements run on every layout change. In practice the cost is small if the dependency tracking is per-node and most nodes' measurements are stable.

The opt-in version (only create a signal when an effect actually reads the measurement) is the right balance: you pay only for what you observe, and the API is one explicit call.

**Verdict.** **Opt-in: `useMeasured(node)` returns a signal of bounds.** Flips toward always-on if it becomes the dominant pattern.

**Confidence.** Medium. **Rank.** ★★★★

---

## D-064 — Flexbox vs grid

**Decision.** Which layout primitives ship as first-class?

**Options.**

- **Flexbox + Grid first-class; subgrid v2.**
- **Flexbox only.**
- **Grid only.**
- **Block + flex + grid + table + multi-col (full CSS).**

**Tradeoff matrix.**

| Option | Use-case coverage | Performance | API surface | Web-author transferability |
|---|---|---|---|---|
| Flex + Grid | ++ | + | + | ++ |
| Flex only | + | + | ++ | + |
| Grid only | + | + | ++ | + |
| Full CSS | ++ | − | −− | ++ |

**Deep dive.**

Flexbox handles 1D layout; Grid handles 2D. Both are needed for serious app UIs. Subgrid (CSS subgrid) lets a Grid item participate in its parent's grid lines — useful for complex form layouts; not needed for v1.

Block layout (the default CSS flow with floats and inline-block) is mostly a legacy holdover; modern UIs avoid it. Carbon does not need to support arbitrary block layout — Taffy provides it but it is a gotcha for consistency.

Multi-column, table layout: niche, can be built atop the primitives.

**Verdict.** **Flex + Grid first-class via Taffy, no block default, subgrid v2.** Flips never.

**Confidence.** High. **Rank.** ★★

---

## D-065 — Constraint solver

**Decision.** Ship a constraint-solver layout in v1?

**Options.**

- **No — Flex/Grid only.**
- **Yes — Cassowary-based, in addition to Flex/Grid.**

**Tradeoff matrix.**

| Option | Expressive power | Perf | Author complexity |
|---|---|---|---|
| No constraints | + | ++ | ++ |
| With constraints | ++ | − | − |

**Deep dive.**

Constraint layouts are powerful: you can express "child A's right edge equals child B's left edge minus 8 pixels, child B's center equals parent center" without nesting wrappers. Apple's Auto Layout and Tk's place manager use Cassowary's incremental simplex solver. The cost is that solvers are slower than Flex (which is greedy, single-pass), and authors find them harder to debug — over- and under-constrained layouts produce non-obvious results.

For Carbon, the right move is to *not* ship constraints in v1, watch what users build, and add a constraint primitive in v2 if the demand is real. AutoLayout-style constraints are also a good candidate for compile-time lowering — the Babel pass could solve constraints at build time and emit Flex/Grid equivalents.

**Verdict.** **Defer to v2.** Flips never for v1.

**Confidence.** Medium. **Rank.** ★★

---

## D-066 — Logical vs physical units

**Decision.** Default unit for size, padding, font?

**Options.**

- **Logical (DIP) — scaled by display DPI; explicit `px` escape.**
- **Physical pixel — what the GPU draws.**
- **`em` / `rem` (relative to font size).**

**Tradeoff matrix.**

| Option | Hi-DPI correctness | Author intuition | Asset alignment |
|---|---|---|---|
| Logical (DIP) | ++ | + | + |
| Physical px | − | + | ++ |
| em/rem | ++ for type | − for layout | + |

**Deep dive.**

A logical pixel (DIP, "device-independent pixel") is what the developer reasons in: a 16-DIP font on a 2× display takes 32 physical pixels. The runtime applies the scale factor at the leaves of layout, so authors don't think about DPI most of the time. This is what Android, iOS, macOS UIKit, and CSS all do.

Physical pixels are necessary for *image alignment* — a 16×16 icon should map to exactly 16×16 physical pixels at 1× and 32×32 at 2× without subpixel distortion. The system needs to know which is which. The pragmatic answer: default to logical, expose a `phys` modifier for cases where physical alignment matters.

**Verdict.** **Logical default, `px` modifier for explicit physical, `em` for type-relative.** Flips never.

**Confidence.** High. **Rank.** ★★

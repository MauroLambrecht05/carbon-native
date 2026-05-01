# 02 — Rendering and `draw`

## A. `draw {}` lowering to Skia op lists

**Problem.** A `draw Card({...}) { rect(...); text(...) }` block must
produce a representation that is cheap to record, cheap to replay, and
re-records only when its inputs change. The natural target is Skia's
`SkPicture` / display-list, but the DSL also has to compose: a `draw`
block embedded in a normal component tree must hit-test, animate, and
participate in layout like any other node.

**Prior art.**
- *Compose* `Canvas` modifier runs a `DrawScope` lambda each frame;
  caching is opt-in via `graphicsLayer`. Hit-testing is per-modifier.
- *SwiftUI* `Canvas { ctx, size in ... }` with `GraphicsContext`; not
  hit-testable by default — the developer adds `.contentShape` or uses
  `Path` views.
- *Flutter* `CustomPainter` with `shouldRepaint`; recorded into a
  `Picture`. Hit-testing via `hitTest` override.
- *Skia* itself: `SkPictureRecorder` produces an `SkPicture` that can be
  replayed N times, including into different surfaces. `SkSL` runtime
  shaders for effects.

**Options.**
1. *Record on every reactive tick.* Each time an input signal changes,
   re-run the draw body into a fresh `SkPicture`. Simple, correctness-
   first; wasteful if 90% of the picture is invariant.
2. *Sub-picture caching by sub-block.* The Babel pass identifies static
   regions (no signal reads) and hoists them into one-time-recorded
   pictures composed at draw time. Best perf; complex compiler.
3. *Fine-grained ops with dependency tracking.* Each Skia op (`rect`,
   `text`) is itself a reactive node; replaying the picture means
   walking the op tree and pulling current values. Closest to Compose's
   model; high overhead per op.

**Recommendation.** Option 2. The DSL is constrained enough — `draw`
blocks have no loops over signals by default, only sequential
imperative-looking ops — that static-vs-dynamic partitioning is
tractable. Fall back to option 1 inside loops or conditionals where the
compiler cannot prove invariance.

**Open questions.**
- Do we expose `SkPicture` to user code, or only the lowered op-list
  domain? Exposing it locks the runtime to Skia forever.
- Can a `draw` block call a `native fn`? If yes, batching (01.C)
  applies inside drawing, which complicates the per-frame ordering.

**Effort.** Option 1 path S-M (proves the pipeline). Option 2 path L.

## B. Composability

**Problem.** A `draw` block can be a leaf inside a normal component tree
(easy) or it can host other components inside it (hard — a chart that
contains a tooltip popup). The DSL syntax `draw Card({...}) { ... }`
suggests the latter is intended.

**Prior art.**
- *SwiftUI Canvas* recently added `Canvas { ... } symbols: { Text(...) }`
  — symbols are sub-views resolved separately and drawn into the canvas
  by ID. Workable but awkward.
- *Compose* `drawWithContent` modifier preserves child composition;
  `Layout` lets a draw composable host children with custom placement.

**Options.**
1. *Pure-leaf `draw`.* A draw block is terminal — it cannot contain
   other components. Charts that need tooltips overlay them in the
   normal tree. Cleanest, most restrictive.
2. *Slot-based composition.* `draw Card({slots}) { rect(...);
   place(slots.tooltip, x, y) }` — slots are real components placed by
   the draw block. Powerful; demands two render passes (compose slots,
   then draw).
3. *Inline component nodes.* Draw blocks can contain `<View>` JSX
   directly. Maximum flexibility; collapses the distinction between
   draw and the tree, which was the point of having draw.

**Recommendation.** Option 2. Slots are rare enough not to dominate the
mental model and powerful enough to handle every chart-with-tooltip
case. Reject option 3 — the value of `draw` is precisely that it is
*not* the tree.

**Effort.** M.

## C. Cache invalidation

**Problem.** A cached `SkPicture` is correct only as long as its inputs
have not changed. Inputs include signal reads, props, layout-computed
size, and theme. We need a stable hash or version that tells the
renderer "your cached picture is still valid for these inputs."

**Prior art.**
- *Flutter* `shouldRepaint(old, new)` — manual; error-prone.
- *Compose* `derivedStateOf` plus `graphicsLayer` provides automatic
  invalidation for the modifier pipeline.
- *React* `useMemo` deps array — manual, similar pitfalls.

**Options.**
1. *Automatic via signal subscriptions.* The draw recording wraps every
   signal read; the cache is invalidated when any subscribed signal
   changes. Same machinery as Char effects. Right answer; needs to be
   implemented carefully to avoid leaking subscriptions.
2. *Explicit dep array.* `draw Card({...}, deps=[a, b]) { ... }`. Familiar
   to React users; manual.
3. *Content-hash invalidation.* Hash the input prop bag and signal
   values; reuse cache when hashes match. Hard to make cheap.

**Recommendation.** Option 1, since Char already owns the subscription
mechanism for effects.

**Effort.** S given the scheduler exists.

## D. Hit-testing

**Problem.** Pointer events arrive in window coordinates and must be
routed to the right `draw` op (or the right slot). Naive solution
re-walks the op list per event; better solutions index the op list.

**Options.**
1. *Walk the op list per event.* Simple; O(ops) per event; fine for
   small drawings, dies on large ones (tens of thousands of ops in a
   chart).
2. *Build an R-tree at record time.* Each op contributes a bounding box;
   pointer events query the R-tree. Standard scene-graph trick.
3. *GPU-side picking.* Render the scene to an off-screen integer buffer
   keyed by op id; sample at the pointer location. Used by some 3D
   editors. Overkill here; gives sub-pixel precision and irregular
   shapes for free.

**Recommendation.** Option 2. R-trees are well understood, fit Skia's
bounding-box per op model, and are cheap to maintain.

**Effort.** M.

## E. Compile-time scene-graph optimization

**Problem.** A static portion of the tree — say a chrome of header,
sidebar, status bar — never changes. Re-walking it every frame is
waste. The Babel pass has full information about which nodes are
parameterized by signals and which are not.

**Prior art.**
- *Solid* compiles JSX to direct DOM ops at build time; only signal-
  dependent fragments produce subscriptions.
- *Marko* "compile-time framework" — does the same for SSR.
- *Game engines* pre-flatten static geometry into a single VBO.

**Options.**
1. *Pre-flatten static regions.* Babel marks subtrees with no signal
   reads as static; runtime emits one `SkPicture` per region at startup;
   per-frame work is composing pictures plus the dynamic regions.
2. *Hoist invariant ops.* Inside a draw block, hoist ops whose args are
   constants out of the per-frame path into a once-recorded picture.
3. *Pre-layout static regions.* If a static region also has static
   layout (no flex-grow children, fixed sizes), run its layout at build
   time and embed the result. Skips a Taffy pass.

**Recommendation.** All three, in that order. Option 1 first — it is
the high-leverage win and reuses the static/dynamic partitioning needed
for cache invalidation. Option 2 is automatic once 1 ships. Option 3 is
last and benefits the cold-start path more than the steady state.

**Open questions.**
- Static regions can become dynamic if they contain a `native signal`
  with a default value the compiler doesn't know. Need conservative
  marking — assume dynamic when in doubt.
- Theme/dark-mode is a global signal that touches "static" subtrees.
  Treat theme as a special root-level dependency that invalidates all
  pre-flattened pictures, or parameterize each picture by theme.

**Effort.** Multi-quarter for the full optimizer; option 1 alone is L.

## F. Comparison summary

| System | Static caching | Composition | Hit-test |
|---|---|---|---|
| Compose Canvas | `graphicsLayer` opt-in | full (modifier chain) | per-modifier |
| SwiftUI Canvas | none auto | symbols slot | manual contentShape |
| Flutter CustomPainter | `shouldRepaint` manual | leaf only | override |
| **Char draw (proposed)** | auto via signal deps | slot-based | R-tree per block |

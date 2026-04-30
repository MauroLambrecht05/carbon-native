# Damage tracking

This is the most leveraged piece of perf work in carbon-native. Not the most novel, not the most architecturally interesting, not the one with the cleanest narrative — but the one where the ratio of (engineering effort) to (user-visible perf and battery improvement) is highest. The reason is structural. We've committed (`tiny-skia-commitment.md`) to a CPU rasterizer. CPU rasterization is fundamentally pay-per-pixel: every pixel we ask the CPU to write costs cycles. The way to make a CPU-rastered framework feel fast is not to make the rasterizer faster — `tiny-skia`'s SIMD paths are already well-optimized — but to ask it to write fewer pixels. Damage tracking is the technique. This file lays it out.

If you've read the source material's `04-rendering-and-gpu.md` "damage tracking levels 1–4" section, what follows will look familiar. The levels are roughly the same. The implementation is different in two important ways. First, we're applying damage tracking to a CPU rasterizer, not a GPU one — which means the savings are larger and the bookkeeping cheaper. Second, we're integrating damage tracking with the reactive system (Solid signals) directly, not bolting it on as a post-hoc invalidation pass. That changes how the bookkeeping works.

## Why damage tracking matters more for us than for a GPU stack

A GPU rasterizer at idle still has to keep its pipeline warm — present a frame at vsync even if nothing changed, schedule the swap chain, possibly recompose with the OS compositor on every vblank. A frame that "redraws nothing" still costs a few microseconds of CPU and a small amount of GPU work. If you skip frames entirely, the OS compositor may decide your window is hung and start showing a beach-ball; it may de-prioritize your window in the compositor's scheduling; on Wayland it may unmap your surface. So even GPU UIs that try to be aggressive about damage tracking generally still produce a frame at vsync, they just produce a frame that says "everything is the same."

A CPU rasterizer can be more aggressive. We control the present cadence directly via `softbuffer`. If we know the UI hasn't changed, we don't have to call into `softbuffer.present()` at all this frame. We can sleep until either an input event arrives or some animation timer fires. The CPU goes from "burning ~5 ms per frame just to ask 'has anything changed?'" to "burning 0 ms until something actually changes." On a battery-constrained laptop running a UI that's idle 99% of the time (almost every desktop UI most of the time), this is the difference between 5 hours of battery and 7 hours of battery. The Linebender team measured similar effects in their own framework's idle benchmarks; `bad practises/03-webview-and-native-rendering.md§4` calls it out for native renderers in general.

The other half of the leverage: even for non-idle frames, most frames change a tiny fraction of the screen. A user typing in a text input changes the cursor and one line of text. A user hovering a button changes that button's background color. A user dragging a window changes the chrome but not the contents. Without damage tracking, every one of these triggers a full-window repaint — a few million pixels of work — even though the actual visual delta is a few thousand pixels of work. That's three orders of magnitude of waste. Damage tracking takes us back to "pay for what you change."

## The three tiers

Damage tracking in carbon-native is three tiers, layered. Each one is a P0 commitment for v1.0, and each adds meaningful complexity. They should be implemented in order; each builds on the prior tier's bookkeeping.

### Tier 1: window-level damage skip

This is the smallest change with the largest absolute impact. The rule: if the reactive state hasn't changed since the last frame, we don't paint anything; we don't present anything; we sleep until either an input event or a scheduled animation tick wakes us.

The implementation is a hash of the relevant reactive state at frame start. If the hash matches the last frame's hash, the scheduler skips paint and present, and the event loop blocks on the next OS event. If the hash differs, we paint normally. The hash itself is cheap — a few hundred nanoseconds for a typical scene graph because Solid's reactive system already knows what changed and we can hash only the changed leaves' values, not the whole tree.

The interaction with animation is the subtle part. An animation is, by definition, a thing that changes between frames even when no input has arrived. The implementation: an animation registers a tick callback at a frame cadence (say, every vsync); the callback updates an animated signal; the signal's update is part of the reactive state; the hash differs; we paint. When all animations complete, the tick callback unregisters; the hash stops changing; we go back to idle. This is structurally similar to how SwiftUI's `withAnimation` works — animations are first-class consumers of frame ticks, not a separate render path.

The interaction with input is the other subtle part. When the user moves the mouse, we receive an OS event; the event wakes the loop; we run the event handler; the handler may or may not change reactive state. If it does, the next frame's hash differs and we paint. If it doesn't (the user moved the mouse but it didn't enter or leave any hover region), we go right back to sleep. Mouse-move events at 1000 Hz on modern displays would be murder if every move triggered a paint; this is how we avoid that without filtering the input.

Effort estimate: 1–2 weeks. The hash needs to live somewhere; the scheduler needs the skip-frame logic; the event loop needs to wait correctly on either OS events or the next animation tick (whichever is sooner). The Solid integration needs to expose "what changed this frame" to the scheduler in a usable way. Most of the work is in the integration, not the hash.

Expected impact: idle-frame CPU drops from ~5 ms to 0 ms. On a UI that's idle most of the time, this is a 20–40% reduction in laptop battery drain attributable to the framework. This is consistent with what the source material's "level 2" section claims and with what other CPU-rastered frameworks have measured.

### Tier 2: subtree-level dirty-rect tracking

Once we know "something changed," the next question is "what?" Tier 2 answers that question by tracking, per-subtree, whether anything inside that subtree's bounding rect changed this frame. The repaint then clips to the union of dirty rects rather than re-painting the whole window.

The bookkeeping: each component (or each Solid effect, depending on granularity) has a bounding rect derived from layout. When a signal write fires that affects rendering inside that component, we mark the component dirty and union its rect into the frame's damage region. At paint time, the renderer takes the damage region as a clip mask and only writes pixels inside it.

The simplest version of this is rect-list damage: a list of disjoint axis-aligned rectangles, computed by unioning the per-subtree dirty rects, and intersected against the window bounds. For most apps, the damage region is one or two rectangles per frame. For complex apps with many simultaneously-animating regions (a dashboard, an animated list), it can be a few dozen rectangles. The cost of computing the union is negligible up to a few hundred rectangles; beyond that, you'd want a hierarchical structure (interval tree, BSP) but you'd also want to ask why the app has hundreds of independent dirty regions per frame.

The hierarchical-dirty-flag structure is the right shape. Each scene-graph node has a "self dirty" flag (this node's own paint changed) and a "child dirty" flag (somewhere below this node, something changed). At paint time, we walk the tree skipping any subtree whose child-dirty flag is unset. At signal-write time, we set self-dirty on the affected node and child-dirty on every ancestor; this is O(tree depth), which is small.

The subtle case is **transparent overlays**. If a translucent tooltip moves over a region, the region under it needs full repaint of everything that was below it, *plus* the tooltip on top — the dirty rect must union over both old and new positions of the tooltip and include all subtrees they overlap. tiny-skia handles this naturally if we get the rect computation right; the rule is "any node whose bounding rect intersects the dirty region needs to be re-painted, in z-order." This is more bookkeeping than the simple case but not architecturally different.

The other subtle case is **layout shifts**. If a signal change resizes a node, every node downstream of it in the layout pass may have new positions. The damage region in that case is "everything downstream of the changed node." This is correct but can be conservative; if a sidebar resizes, the entire main content area gets repainted even though most of its visual content didn't change. The mitigation is Tier 3.

Effort estimate: 3–4 weeks. The per-subtree rect bookkeeping is straightforward; the integration with reactive write tracking is the tricky part; getting the transparency and layout-shift cases right is where the bugs live. Worth budgeting for an extra week or two of polish after the first version lands.

Expected impact: typical UIs go from "few-MB of pixel writes per frame" to "few-KB of pixel writes per frame" on routine interaction. Frame budget on busy frames goes from ~5 ms to ~0.5 ms. The numbers are workload-dependent; the rough rule is 50–95% reduction in paint cost on typical UI interactions.

### Tier 3: cached pixmap LRU for static subtrees

The third tier covers the workload where Tier 2's "repaint the dirty rect" still does a lot of work because the dirty rect is large and most of what's inside it didn't change. Imagine a dashboard with a complex chart, an animated counter overlay, and a static legend: when the counter ticks, Tier 2 marks the counter dirty (small rect) but if the layout depends on the counter's text (it might widen or narrow), the rect grows; if the rect grows past the chart's bounds, we end up repainting the chart even though it didn't change. Tier 3 fixes this by caching the chart's pixmap from the prior frame and re-using it.

The implementation: each component (or each marked subtree) can opt into pixmap caching. When the subtree's reactive dependencies haven't changed for some number of frames (say, 30, to avoid caching things that change on every frame), we promote it to "cached." A cached subtree's first repaint allocates a `Pixmap` of the right size, paints into it, and stores it in an LRU. Subsequent paints, rather than re-painting the subtree, blit the cached pixmap into the frame's damage region. When the subtree's reactive dependencies do eventually change, we invalidate the cache, paint fresh, and consider re-promoting after another 30 stable frames.

The LRU is bounded — say, 64 MB total across all cached pixmaps in a process. When the budget is exceeded, the least-recently-used cache entry is evicted. Eviction means "next time we need that subtree, paint fresh." This is fine; the LRU is an optimization, not a correctness requirement.

The cache key is a hash of (op-list, uniforms): the sequence of paint operations the subtree produces, plus the values of any reactive uniforms. Two visually-equivalent subtrees can share a cache entry, which matters for things like "100 list items that look the same except for the data." (The data is in the uniforms; if the data is the same, the cached pixmap is the same.)

The interaction with **scrolling** is the place this gets interesting. A long scrolling list is the canonical workload where cached pixmaps win big — items scroll on and off screen, but each item's content doesn't change as it moves. The cache key per item depends on the item's data, not its position; the position is applied as a transform at composite time, not as part of the cache. With Tier 3 working correctly, scrolling a 1k-row list is roughly the cost of compositing 30 cached pixmaps per frame, which is on the order of a few hundred microseconds. Without it, scrolling that list is ~50 ms per frame and visibly stutters.

The interaction with **compile-time scene-graph flattening** is the v2 extension. The DSL roadmap (`06-dsl/draw-blocks-question.md`, if and when that decision lands) has an idea: at build time, JSX subtrees that depend only on constants can be flattened into a static op-list, baked into the bundle, and rendered as a single cached pixmap from the very first frame. This is a v1.x concern, not v1.0; mentioning it here to flag that Tier 3's pixmap LRU is the runtime substrate that future compile-time work plugs into.

Effort estimate: 4–6 weeks. The cache, the LRU, the eviction policy, the auto-promotion heuristic, the integration with the scene graph — there are several components, each with its own subtleties. The 30-frame promotion threshold is itself a tuning knob; we should expect to spend some time on it.

Expected impact: chrome-heavy apps (settings pages, dashboards, scrolling lists) see 50–90% reduction in paint cost on routine interaction. Apps with no static subtrees see no benefit. The Tier 3 work pays off most for the apps that need it most.

## How damage tracking interacts with the rest of the renderer

Damage tracking touches every other piece of the renderer in some way. The notable interactions:

**With text shaping (`text-shaping.md`).** Shaped glyph runs are expensive to compute; if a text node hasn't changed, we don't want to re-shape its content. The shaped-run cache lives at the layout/text-paint boundary, separately from the pixmap cache. The pixmap cache covers the rasterized output; the shape cache covers the shaped run. Both are useful; both are independent.

**With the glyph cache (`glyph-cache-and-fonts.md`).** Per-glyph rasterizations live in their own cache, indexed by (font, glyph ID, size). This is the smallest unit of caching and the most universally hit. It's separate from both shape cache and pixmap cache.

**With AccessKit (`accesskit-strategy.md`).** When we skip a frame's paint due to Tier 1, do we still update the accessibility tree? Yes — the a11y tree is independent of pixel paint and updates on its own cadence. AccessKit consumers (screen readers) don't care that we're not painting; they query the tree directly. The thing to ensure is that "scene-graph mutation" and "frame skipped" don't desync the a11y tree from what's on screen.

**With the canvas plugin (`canvas-plugin-and-wgpu.md`).** A `<Canvas>` element can be its own dirty-rect: when the canvas's content changes, the plugin produces a new pixmap (or, in the texture-handle path, a new texture), the kernel marks the canvas's rect dirty, the next paint composites the new pixmap or texture into the right location. The canvas plugin itself manages whether anything inside the canvas changed; the kernel just sees "the canvas is dirty" or "the canvas is clean."

**With the scheduler.** The scheduler decides when to paint. With damage tracking, the scheduler decision becomes: "paint if (a) input arrived and changed state, (b) animation ticked, (c) explicit invalidate was called." Otherwise, sleep until next event. The scheduler integration is where a lot of the Tier 1 work lives.

## What can go wrong

Three failure modes worth flagging.

**Stale pixmaps.** If a Tier 3 cache invalidation is missed — a signal change that should re-paint a subtree didn't trigger cache eviction — the user sees a stale pixmap. This is a real risk because cache invalidation across reactive boundaries is a known-hard problem. The mitigation is to be conservative: invalidate on any reactive dependency change, even if we're not sure it visually affects the subtree. Over-invalidation means slightly higher paint cost; under-invalidation means visible bugs. Pick over-invalidation as the default.

**Animation jank from skipped frames.** If Tier 1's "skip frame when nothing changed" misfires during an animation — the animation is updating but the hash isn't seeing the update because the animation's signal isn't part of the hash — the user sees stuttering. The mitigation is to register every animated signal with the hash explicitly. The Solid integration knows about all reactive dependencies; the hash should derive from that, not from a hand-curated list.

**Damage rect blow-up.** If many small simultaneous changes produce many small dirty rects, the damage region is the union of all of them. The union is conservative and grows quickly. In pathological cases, the damage region is "the whole window," at which point we've done a lot of bookkeeping for no benefit. The mitigation is to short-circuit: if the damage region's area exceeds, say, 70% of the window's area, just repaint the whole window and skip the per-rect tracking for this frame. This is a heuristic; the exact threshold is workload-dependent.

## Measurement and CI

The damage-tracking work is exactly the kind of thing that erodes silently if we don't measure it. The plan:

The Tracy zones from `02-binary-size-and-cold-start/tracy-instrumentation.md` cover paint and present. After Tier 1 lands, an idle frame should show "paint zone: skipped" in the trace. If a regression makes idle frames paint, Tracy catches it.

The CI gate from `16-performance-baselines/` should include "idle-CPU under 0.5%" as a continuous metric. If a PR pushes idle CPU above the threshold, it fails.

The snapshot tests from `headless-and-snapshot-tests.md` exercise paint with damage tracking on. If damage tracking incorrectly skips a needed paint, the snapshot diverges from the golden, and the test fails. This is the strongest correctness check we have.

Finally, the per-tier benchmark suite. Tier 1 is measured by idle-CPU. Tier 2 is measured by paint-cost on a "single-button-state-change" microbenchmark (should be near-zero). Tier 3 is measured by scroll-cost on a "1k-row scrolling list" microbenchmark (should be one-order-of-magnitude smaller than naive). All three live in the test suite and run on every release.

## Where this connects in the roadmap

`16-performance-baselines/damage-skip-and-idle.md` is the file that owns the metrics and CI gates for this work. The implementation lives in this epic; the measurement and the targets live there. They're paired.

`02-binary-size-and-cold-start/tracy-instrumentation.md` provides the measurement infrastructure that lets us know whether damage tracking is actually skipping the frames we expect. Tier 1 is hard to get right without Tracy.

`08-framework-layer/` (whichever file ends up owning the reactive integration) is where the "what changed this frame" hash gets sourced from. Tier 1 depends on Solid's reactive system being introspectable enough to produce that hash cheaply.

## Open sub-questions

1. **Tier 1 hash strategy: incremental vs full?** A full per-frame hash is O(state size). An incremental hash that XOR-folds individual signal-write deltas is O(writes per frame), which is much smaller for typical workloads but harder to get right. Probably ship full first, optimize to incremental if profiling shows it matters.

2. **Per-subtree pixmap cache opt-in vs auto-promotion?** Tier 3 above describes auto-promotion after 30 stable frames. An alternative: developer opts in via a `cache` modifier on the JSX element. Auto-promotion has lower author burden; opt-in is more predictable. Probably ship auto-promotion as default and opt-in as override.

3. **Eviction policy: pure LRU or weight-by-paint-cost?** A subtree that costs 100 ms to paint is more valuable to cache than one that costs 1 ms. A weighted LRU reflects this. The bookkeeping cost is small; whether it's worth doing in v1 depends on the workloads. Probably defer to v1.x.

4. **Damage rect granularity for text inputs?** A text input's cursor blink is a frame-by-frame change in a single small rect. Should we special-case it? Probably yes — the cursor's bounds are well-known; it's a small, predictable rect; no general damage-tracking infrastructure should have to discover it. A specific "cursor-only repaint" path may be worth ~1 day of work.

5. **When a window is partially occluded, do we skip painting the occluded region?** The OS compositor may already do this for us (most modern compositors don't redraw occluded regions). Worth checking; not worth implementing ourselves if the compositor handles it.

6. **GPU canvas plugin per-frame integration cost.** The canvas plugin produces pixmaps per frame; those pixmaps need to be composited into our paint surface. The compositing cost is small (a single image-blit) but real. With damage tracking on, we only composite when the canvas is dirty. The interaction between plugin-side dirty tracking and kernel-side dirty tracking needs to be specified clearly.

These can wait. Tiers 1 and 2 are the v1.0 commitments. Tier 3 is v1.0 if we can; v1.1 otherwise. The hash, the cache, the eviction policy, the rect math — none of this is novel. Slint, Iced, the Linebender stack, every modern UI framework has done it. We're picking proven patterns and applying them to a CPU-rastered framework where the leverage is uniquely high.

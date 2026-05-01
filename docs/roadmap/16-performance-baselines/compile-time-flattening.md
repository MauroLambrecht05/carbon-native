# Compile-time scene-graph flattening and the subtree pixmap LRU

Of every perf optimisation discussed across `carbon-ideas/`, this one is the single highest-leverage item that hasn't been specified concretely. It shows up in `_archive/00-triage-synthesis.md` as Epic OPT-4 ("Subtree damage cache + compile-time scene-graph flattening"); it shows up in `carbon-ideas/features/performance/04-rendering-and-gpu.md` as "Level 4 op-level dirty"; it shows up in `production/v2/01-performance.md` as the v1.4 "static-region pre-flattening." Every source touches it briefly. None pins down what the Babel pass actually does, what the runtime caching looks like, or where the leverage is concretely.

This file is the brief that pins it down. The work has two halves, related but separable: a *compile-time* half (a Babel transform that detects subtrees that depend only on constants and static signals, and emits them as flattened op-lists rather than reactive JSX) and a *runtime* half (an LRU cache of pre-rasterized pixmaps for those flattened op-lists, with auto-promotion of subtrees that have been stable for several frames). Together they collapse the per-frame paint cost of chrome-heavy apps by 50–90% on idle and near-idle interaction.

This is v1.1 work, not v1.0. The infrastructure required (the Babel pass to detect lift-eligible subtrees, the runtime to cache and compose pixmaps) is enough work that doing it in v1.0 displaces other v1.0 work. v1.0 ships window-level damage skip (the cheap-and-fast version); v1.1 ships compile-time flattening and the pixmap LRU (the bigger lever). This file describes the v1.1 work in enough detail that v1.0 doesn't paint itself into a corner.

## What the optimisation actually buys

A typical desktop app has chrome — the parts that don't change. A title bar with the app name. A sidebar with navigation links. A status bar at the bottom. A toolbar of buttons. These are static or near-static; they react to state changes (selected tab, unread count badge) but the overwhelming majority of pixels they paint are invariant frame-to-frame. In a settings panel, perhaps 90% of the surface area is chrome that hasn't changed in seconds.

Today, even with window-level damage skip, when *anything* changes (a single signal anywhere in the app), the entire window is repainted. The chrome is re-rasterized into the pixmap from scratch. tiny-skia happily does it — it's fast — but it's wasted work. The chrome's pixels are identical to last frame's; we're recomputing them.

Subtree-level damage tracking (`07-renderer/damage-tracking.md`) addresses this partially: it limits the repainted region to the bounding box of the changed subtree. If the changed subtree is the toolbar's notification badge, only the badge's bounding rect repaints. The chrome is left alone; the previous frame's pixmap (or the parts of it covering the chrome) is reused.

Subtree damage tracking gets us most of the way. What it doesn't address is the *cost of rasterizing the changed subtree*, which is still tiny-skia walking through the JSX-derived op list, executing each op, writing pixels. Even a small repainted region is a few hundred microseconds of work — fine in absolute terms, but every microsecond accumulates across the frame budget.

Compile-time flattening + pixmap LRU collapses *that* cost too. The Babel pass identifies subtrees that don't depend on signals (or depend only on signals that are themselves static — `useTheme`, `useDPI`, etc.). For those subtrees, the runtime maintains a pre-rasterized pixmap, painted once when the static state was last seen, then reused indefinitely until the static state changes. The toolbar's *icon* never gets re-rasterized — its pixmap is in the cache, blitted on every frame that references it.

The net effect on a chrome-heavy idle app: paint cost drops 50–90% even when paint is happening. On the kitchen-sink shape, with a heavy sidebar and a small dynamic content area, the win is closer to 90%. On a fully-dynamic app (a video player, a 3D scene, a chart with continuously updating data), the win is closer to zero. Most apps look more like the first.

## The compile-time half: the Babel pass

The pass is a Babel transform that runs as part of the build pipeline (`05-build-pipeline/`). Conceptually it does:

1. **Walk the JSX tree.**
2. **For each subtree, ask: do any of its expressions read a non-static signal?** A "non-static signal" is one whose value can change without a code reload. Theme tokens are static (they change only with code or with a reactive theme switch, which counts as a structural change). DPI is static. The current locale is static-ish (changes only on language switch). User-input-driven signals are dynamic. Network-fetched data is dynamic.
3. **If no dynamic signals are read in the subtree, mark it as lift-eligible.** Lift-eligible subtrees can be flattened.
4. **For lift-eligible subtrees, emit a flattened op list.** Replace the JSX subtree with a special intrinsic (`<__StaticSubtree opList={STATIC_OPS_42} />`) where `STATIC_OPS_42` is a `&'static [DrawOp]` baked into the bundle.

The mechanism for "ask if a signal is dynamic" is the existing capability-collection mechanism extended one step. The `@needs` decorator collector (`carbon-ideas/DSL/docs/04-permissions.md` and `04-security-and-capabilities/`) already walks JSX expressions to find capability calls. Adding "and find signal reads, with their reactive class" is a parallel walk of the same shape.

The "reactive class" of a signal is part of the signal-creation API. We already distinguish theme/DPI from user-state signals informally; the Babel pass formalises it. A `createSignal(0)` defaults to dynamic. A `createStaticSignal(0)` (or some such API; name TBD) is declared static and is eligible for compile-time lifting. Theme tokens, DPI, locale all become `createStaticSignal` under the hood.

This means the Babel pass needs cross-module visibility — it must know whether a signal imported from another file is static or dynamic. The signature-based incremental graph from `05-build-pipeline/` already does cross-module type inference for signals (because Solid's reactive types propagate); extending it to track the static-vs-dynamic class is a small addition.

What gets lifted, in practice. A subtree like `<View><Text>Settings</Text><Spacer /><Icon name="gear" /></View>` reads no signals at all — pure static text plus a static icon name. It lifts entirely. A subtree like `<View><Text>Settings ({count()})</Text></View>` reads `count()`, a dynamic signal — it does not lift; the runtime renders it normally. A subtree like `<View style={theme().panel}><Text>Settings</Text></View>` reads `theme()` (static) and renders static text — it lifts, with the theme value snapshotted at lift time. When the theme changes, the lifted op list is regenerated (the static signal write triggers a cache eviction).

The lifted op list is a serializable representation of "everything tiny-skia needs to do to paint this subtree given a position offset and a clip rect." Op kinds: `FillRect`, `FillPath`, `DrawText` (with a glyph-id list, not a string — the shaping has been done at compile time), `DrawImage` (with a static image handle), `BeginClip` / `EndClip`, etc. The op list is a flat array of tagged unions; each entry is small (16–32 bytes); a typical chrome-heavy subtree is 50–500 ops; a complex screen might be 2000.

The `&'static [DrawOp]` representation matters for two reasons. First, it's zero-allocation at runtime — the array lives in the read-only data segment of the binary, never copied. Second, it's hashable — two subtrees with the same lifted op list (same theme, same content, same DPI) have the same hash, which is the cache key for the pixmap LRU.

## The runtime half: the subtree pixmap LRU

The cache is a `LruCache<DrawOpListHash, Pixmap>` keyed by the hash of the op list (and the size of the subtree's bounding rect, since the same op list at a different size is a different pixmap). Capacity: bounded at 64 MB across all entries (enough for 30–80 typical chrome subtrees at typical sizes), with LRU eviction.

Cache operation. When a frame paints, for each lift-eligible subtree it encounters in the scene graph:

1. Compute the hash of the op list + bounding-rect size.
2. Look up the hash in the LRU.
3. **Cache hit**: blit the cached pixmap into the frame's pixmap at the subtree's position. ~50 µs for a typical subtree.
4. **Cache miss**: rasterize the op list into a fresh pixmap (or directly into the frame pixmap, then capture). Insert into the LRU. ~500 µs — 5 ms for a typical subtree.

The first frame after a static-signal change pays the cache miss cost; subsequent frames pay only the blit cost. Across 60 frames per second, 59 of them are blits. The amortised cost is dominated by the blit, which is ~10× cheaper than rasterization.

Auto-promotion to the cache. Not every subtree is worth caching. A subtree that's seen for one frame and never again (a transient overlay, a hover tooltip) wastes cache space if cached eagerly. The promotion heuristic: a subtree must be seen in 30 consecutive frames before being promoted. After 30 frames, the cost of promotion (one rasterization) is amortised across the next ~1800 frames (30 seconds at 60 Hz), giving a comfortable break-even. Until promotion, the subtree is rasterized inline every frame.

The 30-frame threshold is a hyperparameter; the exact value tunes against measured behaviour. Faster-decaying caches give back memory faster but lose more caching opportunities; slower-decaying caches hold onto stale entries. Default of 30 is a starting point; we'll tune from real workloads.

Eviction. LRU plus a cap of 64 MB. When the cap is hit, the oldest entries (by last-touch frame) are evicted until under-cap. The 64 MB number is generous — at typical-subtree pixmap sizes (say, 200×100 RGBA = 80 KB), it's room for 800 cached subtrees, which is well above any real app's chrome count. Cap can be tightened in a memory-constrained context (`carbon.toml` setting, possibly).

## Interaction with subtree-level damage tracking

This work depends on `07-renderer/damage-tracking.md`'s subtree damage tracking. The damage tracker tells us which subtrees changed since last frame; the pixmap LRU tells us which subtrees have cached pixmaps; together they decide what to paint:

- **Subtree didn't change since last frame**: don't paint at all; the previous frame's pixmap (in the window's main pixmap) still has the right pixels. (Window-level damage skip already handled this case if *no* subtree changed.)
- **Subtree changed AND has a cached pixmap AND the cache hash still matches**: blit the cached pixmap; cheap.
- **Subtree changed AND has a cached pixmap BUT the cache hash differs (the static state changed)**: invalidate the cache entry; rasterize fresh; insert.
- **Subtree changed AND no cached pixmap**: rasterize fresh; possibly insert (if past the 30-frame threshold) or just paint inline.

The decision tree is small. The work is wrapping it correctly into the renderer's existing paint pass.

## What "lift-eligible" actually catches

It's worth being concrete about what the Babel pass is and isn't able to lift, because the marketing claims here can drift.

It catches:

- Headers, footers, sidebars, status bars where the content is mostly static text and icons.
- Settings-panel chrome (labels, group boxes, dividers, buttons that don't depend on app state).
- Modal and dialog frames (the chrome around the modal, not the modal's body).
- Empty states ("Nothing here yet" with a static illustration and a button).
- Static dashboards (a layout of static cards displaying real-time data — the cards' chrome is lift-eligible; the data inside isn't).

It doesn't catch:

- Components that read user-state signals directly (a TextInput showing the user's typed value).
- Animated components (animations are dynamic by definition).
- Components whose layout depends on dynamic state (a list whose item count is signal-driven).
- Components that read locale-driven content (`t('label.settings')` — if the locale signal is dynamic, the lifted text would be wrong on locale change). Mitigation: the locale signal can be classed as static, with a lift-cache invalidation on locale change.

The 50–90% paint-cost reduction comes from real apps having a lot of the first list and not too much of the second. A pathological all-dynamic app sees zero benefit; a chrome-heavy app sees the high end.

## What about the `<Canvas>` case

The `<Canvas>` JSX intrinsic (used by the carbon-canvas plugin for GPU drawing or by app code for custom 2D drawing) is a special case. The triage doc names it explicitly: "Babel pass detects `<Canvas>` regions whose ops depend only on constants; emits a flattened `&'static [DrawOp]`."

The reasoning: a `<Canvas>` block whose draw operations are written in code (not JSX) often consists of a sequence of tiny-skia calls that depend on a small set of inputs. If the inputs are static, the whole canvas's output is static, and we can lift the entire op list at compile time, replacing the canvas's draw closure with a baked op-list reference.

Concrete example. A `<Canvas>` that draws a logo with five gradient stops, two paths, and one text label, all from constants — the Babel pass walks the canvas's draw closure body, evaluates each tiny-skia call with the constant inputs, produces an op list, baked into the bundle. At runtime the canvas just blits its cached pixmap.

This is the canvas-specific variant of the general subtree lifting. Same machinery, different entry point (the canvas closure walker rather than the JSX walker). The win is the same: rasterizing the canvas op list once at startup (or once on theme change) and blitting forever after.

There's a subtlety: not every `<Canvas>` block is liftable. A canvas that draws a chart from data, a canvas that animates particles, a canvas that's rendering 3D — none of those are static. The Babel pass needs to detect and bail; bailing is the safe default ("we couldn't prove this is static, so we run it normally"). Detecting the static case is the win.

## Memory budget

The 64 MB cap on the pixmap LRU is meant to be substantial-but-not-runaway. A few sanity checks against the v1.0 idle memory target of <80 MB RSS:

- 64 MB of cached pixmaps + ~15 MB of kernel + plugin code + ~5 MB of bundle/heap = 84 MB. Above the 80 MB target.
- But: the 64 MB cap is the *peak*, not the typical. At idle on counter-app, the cache holds maybe 100 KB. At active usage of a chrome-heavy app, it holds maybe 5–15 MB. Hitting 64 MB requires deliberately churning a large variety of cached subtrees.
- The 80 MB target is for counter-app; the realistic kitchen-sink number is higher and the cap is correspondingly less load-bearing.

For v1.1 ship, default cap is 32 MB (more conservative); plumb a `carbon.toml` setting to raise it for memory-flush apps that benefit from it. Tune from data.

## Engineering effort

This is a multi-week project, not a person-week:

- **Babel pass for subtree detection**: 1–2 weeks. Walk JSX, propagate static/dynamic class through expressions, mark lift-eligible subtrees, replace with intrinsic. Builds on the existing capability-collector machinery.
- **Op-list serialization format**: 3–5 days. Tagged-union representation of tiny-skia operations, serializable to `&'static [DrawOp]` in the bundle. Includes the glyph-list-per-text representation (text shaping at compile time).
- **Compile-time text shaping**: 1 week. For lifted text, run rustybuzz at compile time against the bundled font, emit glyph IDs + positions instead of strings. Saves runtime shaping cost.
- **Pixmap LRU implementation**: 3–5 days. `lru` crate or similar; cache key is op-list hash + size; eviction policy.
- **Auto-promotion heuristic**: 2–3 days. Per-subtree usage counter; promote at threshold; cross-frame state.
- **Cache invalidation on static-signal change**: 3–5 days. When a static signal writes, evict cache entries that depend on it. Requires per-cache-entry dependency tracking — small SoA: `(op_list_hash, set_of_static_signal_ids)`.
- **Renderer integration**: 1 week. Wire the cache lookup into the paint pass; handle the four-way decision tree (didn't change / cached hit / cached miss / not eligible).
- **Tests**: 1 week. Visual snapshot tests for cached vs uncached output (must match pixel-for-pixel); cache-correctness tests; cache-eviction tests; performance microbenchmarks.

Total: 6–8 weeks for a full ship. v1.1 timeframe.

The win, recapped: paint cost on chrome-heavy apps drops 50–90% even during active interaction. Cached pixmap RAM bounded at 64 MB (configurable). Most leverage comes from "the chrome is invariant frame-to-frame" being made cheap to express; less leverage from the canvas case but still meaningful for plugin-heavy apps.

## Why this is "the single highest-leverage item not yet specified concretely"

The phrase comes from the source material's prioritisation. Compared to the other v1.x perf items:

- **Window-level damage skip** is higher-leverage on idle (collapses idle frames to 0 work) but doesn't help during active usage.
- **mimalloc swap** is a 5–15% steady-state CPU win, distributed across all the work.
- **Compiler flag tuning** is 1–8% binary-size, not directly perf.
- **Tracy zones** are foundational but don't themselves make anything faster.
- **Reactive-system tuning** (lanes, generation counters) is incremental.

Compile-time flattening + pixmap LRU is the only item where the *active-usage* paint cost drops by an order of magnitude, on a chrome-heavy app. The win is shaped differently from the others — it's per-app proportional to chrome density, where other wins are uniform — but for the apps it helps, the help is large.

The reason it's "not yet specified concretely" is that it spans Babel (compile-time) and Rust (runtime), neither of which has authority over the other. The Babel work is in `05-build-pipeline/`; the runtime work is in `07-renderer/`; the perf justification is in `16-performance-baselines/`. No single epic owned the integration story until this file.

## Cross-references

- `07-renderer/damage-tracking.md` — the subtree damage tracking that this work depends on.
- `damage-skip-and-idle.md` — the v1.0 window-level skip; this work is the v1.1 next tier.
- `05-build-pipeline/` (signature-based incremental graph) — the Babel pass piggybacks on the same module-graph infrastructure.
- `04-security-and-capabilities/` (capability collector) — the Babel pass uses the same expression-walking machinery.
- `02-binary-size-and-cold-start/tracy-instrumentation.md` — Tracy zones around the cache-lookup and rasterization paths are the verification mechanism.

## Open sub-questions

1. **What's the exact API for static-vs-dynamic signal classification?** Is it `createStaticSignal(value)` distinct from `createSignal(value)`? An attribute on the type? An annotation? The triage doc doesn't pin it. Probably `createStaticSignal` is the cleanest API; existing apps use `createSignal` and get the dynamic default; opting in to static is explicit.

2. **Does the Babel pass need to run at HMR time?** When a developer saves a file in `dev` mode, the lifted op lists need regeneration. This is fine for small edits (Babel reruns), but may introduce HMR latency. The mitigation is per-module caching of lift results, invalidating only the touched module's lift output. v1.1 work; piggybacks on the build cache from `05-build-pipeline/`.

3. **What's the format of the baked op list?** A serialised tagged-union array, but the serialisation format matters for kernel-side deserialisation cost. bincode is fast but Rust-only; CBOR / MessagePack are cross-language but slower. Probably bincode or rkyv (zero-copy deserialisation), since the op list is consumed only by the kernel.

4. **Compile-time text shaping on what fonts?** rustybuzz operates on a font file. Lifting text requires the bundled font to be available at compile time. For apps that load custom fonts at runtime, the lifted text fallback path is uncached. Probably restrict lifting to text in the bundled font; non-bundled fonts go uncached.

5. **Are there pathological cache patterns to defend against?** A UI that creates and destroys thousands of distinct lifted subtrees per second would thrash the LRU. Realistic? Probably not for desktop UIs, but a pathological case might exist. Mitigation: the auto-promotion threshold (must be seen in 30 consecutive frames) prevents transient subtrees from poisoning the cache.

6. **DPI handling and the cache.** The cache key includes the bounding rect size; DPI changes don't change the bounding rect (we render at logical pixel sizes), but they do affect what tiny-skia produces. Probably the DPI signal needs to be classed as a cache-invalidating static signal. Confirm.

These are settle-as-implementation-progresses questions; none blocks initial design.

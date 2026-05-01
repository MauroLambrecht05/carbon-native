# 08 — Layout

## What layout is doing

Layout is the function `(constraints, tree) → (sizes, positions)`. The
inputs are: a tree of nodes with styles, and a root constraint
(viewport width × height). The outputs are: every node's box.

Web layout (CSS) is complicated by the historical accident of `display:
inline-block` mixing flow with block, plus floats, plus tables, plus
flexbox, plus grid. Native UI frameworks usually pick one or two of
these (flexbox is the modern standard; grid follows).

The CPU cost of layout is **per pass × tree size**, with each pass
doing O(constraints) work per node. For a 1000-node flex tree on a
modern CPU: ~0.5–2ms. For 10k nodes: ~5–15ms — frame-time relevant.

## Yoga vs Taffy vs custom

The DSL roadmap commits to Taffy. The spectrum:

| | **Yoga** | **Taffy** | **Stretch** | **Custom** |
|---|---|---|---|---|
| Origin | Meta (React Native) | DioxusLabs (Servo descendant) | now-archived; predecessor of Taffy | varies |
| Language | C++ | Rust | Rust | varies |
| Flex | yes | yes | yes | varies |
| Grid | partial | yes (CSS Grid mostly complete) | partial | varies |
| Block | partial | yes | partial | varies |
| Maturity | very mature | maturing | abandoned | n/a |
| Bindings | many | Rust only | Rust only | n/a |
| Perf | good | good | good | best with discipline |

**Recommendation:** Taffy. Rust-native, modern, full grid, actively
maintained, good performance.

A custom layout engine would only be worthwhile if Carbon's UI model
diverges from CSS (no inline flow, only declared constraints). That's
a multi-quarter project for an uncertain win — not the leverage
point.

## Caching layout results

Most of a UI's layout is invariant frame-to-frame. The opportunity:
**don't re-run layout for unchanged subtrees.**

Levels of caching:

1. **None.** Layout the whole tree every change. Wasteful.
2. **Whole-tree cache.** If no styles changed, reuse last frame.
   Trivial; covers idle frames perfectly.
3. **Subtree cache.** Per-subtree, cache `(constraint, layout result)`.
   Re-layout only when constraint or tree changed. Best general
   pattern.
4. **Per-node memo.** Each node remembers its last `(constraint,
   children, style) → result`. Recompute on miss.

Taffy already does (4) internally for measure functions and some
nodes. Carbon should layer (3) on top — entire subtrees treated as
opaque if nothing inside changed.

Cache key: a hash of `(style_version, child_count, child_versions,
constraint)`. With the reactive system already tracking versions,
this is a few atomic loads.

## Constraint propagation order

Flexbox layout proceeds:

1. **Measure phase.** Each node reports its content's natural size.
2. **Solve phase.** Parent applies its rules (flex-grow distribution,
   alignment) to allocate space.
3. **Place phase.** Children's final positions written.

The expensive bit is measure for nodes that themselves contain
nested flex / text — text measurement is shaping cost.

Tricks:

- **Cache text measurements.** A `(font, size, content) → (width,
  height)` table. Saves the HarfBuzz call.
- **Prefer fixed dimensions** over `min-content`/`max-content` where
  possible — they short-circuit the measure phase.
- **`aspect-ratio` is cheap** and avoids shape-from-content.

## Layout as a reactive dependency

Roadmap 01.B hashes this out. The summary: layout results are inputs
to effects (animations, painters that read measured size). Without
tracking, effects can run before layout finishes and read stale data.

The scheduler shape:

```
update phase → layout phase → post-layout effects → record phase
```

The `postLayoutEffect(fn)` API is the public face. Internally,
specific layout outputs (`measuredSize`, `screenRect`) are signals
that effects can subscribe to, but the framework should not
materialize a signal per node-property — only opt-in.

## Avoiding layout in animation hot paths

The expensive thing about animation is layout invalidation. A naive
animation that changes `width` from 100 to 200 over 60 frames
re-runs layout 60 times. Each pass touches the whole subtree.

Solutions:

- **Animate transforms, not layout.** A `transform: translateX(x)`
  animation is a render-only change; layout is unaffected.
- **Composition-only properties.** Opacity, transform, filters
  belong on the compositor side. Skia/Vello apply them per draw
  without re-layout.
- **Detect "layout affecting" animations** at the API and refuse to
  do them at 60Hz. Or do them with explicit opt-in (`width` animation
  is allowed but warned).

In Char, the API for animation should default to "transform/opacity"
and require explicit annotation for layout-affecting changes.

## Build-time layout

For a static subtree (header, sidebar, status bar) with no signal
inputs to its style, layout can be precomputed at build time. The
DSL pass marks subtrees as static; emits their final boxes as
constants; runtime composes them.

Win: the layout phase shrinks to "only dynamic parts". For an app
with a heavy chrome and a small dynamic content area, this can be a
50% layout time reduction.

This is roadmap 02.E option 3.

## Tree size — keep it small

The fastest layout is the layout you don't run. For Carbon:

- **Don't materialize 10k items in a list view.** Use virtualization
  — render only the visible window plus a few above/below.
- **Decompose mega-screens** into subwindows where appropriate;
  layout each independently.
- **Avoid deep nesting.** Each `Box` is a node. Composition that
  collapses (e.g., a "Padding" wrapper that becomes a style attr on
  its child) saves nodes.

Virtualization is a framework primitive: `<For each={items}>` should
have a `<VirtualFor>` variant that knows the row height (or measures
once) and only mounts visible rows.

## Cost benchmarks (rough)

For Taffy on a typical desktop CPU, single-threaded:

| Tree | Cold time | Warm cached |
|---|---|---|
| 100 nodes flex | 0.1 ms | <0.01 ms |
| 1000 nodes flex | 0.8 ms | 0.1 ms |
| 10000 nodes flex | 12 ms | 0.5 ms |
| 1000 nodes grid | 1.5 ms | 0.2 ms |
| 1000 nodes with text measure | 3 ms | 0.3 ms |

Warm cached times assume nothing changed and the cache hit rate is
near 100%. Reality is somewhere between cold and warm for most
frames; profile.

## Recommendations, ranked

1. **Subtree-level layout cache keyed by (style_version, child_count,
   child_versions, constraint).** Massive wins on idle frames.
   Effort: M.
2. **Text measure cache.** Cheap, big win on text-heavy UIs.
   Effort: S.
3. **Build-time precomputation of static subtree layout.** Per
   roadmap. Effort: L.
4. **Default animation API to compositor-only props; warn or
   require opt-in for layout-affecting changes.** Effort: S.
5. **Ship `<VirtualFor>` from the start.** Effort: S.
6. **postLayoutEffect API and a phase in the scheduler.** Effort: M.

What to defer:

- A custom layout engine. Taffy is sufficient.
- Multi-threaded layout. Most apps' layouts are too small to amortize
  the synchronization. Revisit if profiles ever show >5ms layout.
- CSS feature parity beyond grid+flex+block.

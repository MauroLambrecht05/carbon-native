# Stdlib Components + Animation/Gesture

## Why this is Tier 0

React Native shipped without a real component library and the ecosystem fragmented (NativeBase, React Native Paper, Tamagui, ad infinitum). Flutter shipped with Material + Cupertino baked in, and the ecosystem stayed coherent. The lesson is unambiguous: **ship the buttons.** A custom-renderer framework that doesn't ship widgets forces every adopter to write virtualized scrollers from scratch, and they will get it wrong.

## Recommendation: separate package, not in `framework/core`

```
stdlib/
├─ primitives/      # button, view, text, image, pressable
├─ controls/        # input, checkbox, switch, slider, select
├─ surfaces/        # card, sheet, dialog, popover, tooltip
├─ collections/     # list, virtualized scroller, grid, table
├─ navigation/      # stack, tab bar, sidebar, breadcrumbs
└─ feedback/        # spinner, skeleton, toast, progress

motion/
├─ animation/       # springs, tweens, timeline, scroll-linked
└─ gesture/         # tap, pan, pinch, drag, recognition state machine
```

Keeping stdlib out of `framework/core` matters because the framework should be usable for apps that *don't* want a generic widget library (e.g., a creative tool that draws everything custom). Flutter's `dart:ui` vs `package:flutter` split is the precedent.

## Animation: in `motion/`, not in `framework/core`, not as a plugin

Three options, ranked:

1. **Separate `motion/` package, hooked into the framework's scheduler.** *Pick this.* Animations are reactive values that update per frame. They need scheduler privileges (frame callbacks, vsync alignment) but they don't belong in the core reactivity primitives. Framer Motion's split from React is the analog.
2. In `framework/core`. Bloats core; couples release cadence; bad.
3. As a plugin. Cross-FFI per-frame is performance suicide. Rejected.

API sketch — declarative, signal-driven, like SwiftUI/Framer Motion:

```ts
const x = signal(0);
const animatedX = animate(x, { type: "spring", stiffness: 200 });

draw Box() { rect({ x: animatedX(), y: 0, w: 100, h: 100 }); }
```

The animation runtime owns its own dirty-flag; on each frame it advances state and pushes a new value into `animatedX`, which triggers the dependent draw via the normal reactivity path. No special-casing in the renderer.

## Gestures: state machine, not callbacks

Callback-based gesture systems (touchstart/move/end on the web) are the wrong abstraction for multi-finger or competing recognizers. SwiftUI's gesture combinators and Flutter's `GestureArenaManager` solve "two recognizers want the same touch" cleanly; Carbon should adopt the arena model.

```ts
const drag = gesture.pan({ threshold: 8 });
drag.onUpdate((ev) => x.set(x() + ev.dx));

<Pressable gesture={drag}>...</Pressable>
```

Recognizers declare priority; the arena resolves conflicts; touches dispatch only after a winner is decided.

## Virtualized list — the make-or-break component

If the framework can't render a 100k-row list at 60fps, no one will use it for real apps. Build a windowed list as a first-class engine primitive: the Rust side knows about row indices and only constructs Char nodes for visible rows. This is one of the few cases where the framework, the renderer, and the stdlib must co-design.

## v1 vs later

**v1:** primitives, basic controls (button/input/checkbox/switch), card, dialog, list (virtualized), basic spring animation, tap + pan gestures.
**Later:** rich text editing, table with sticky headers, drag-and-drop, scroll-linked animation, pinch/rotate, complex motion choreography.

## Risks & dependencies

- Theming coupling — stdlib must consume tokens (doc 06), not hard-code values. If this slips, retrofit will be painful.
- Platform conventions — macOS users expect a different switch than Windows users. Provide a `mode: "platform" | "material" | "carbon"` per-component prop, defaulting to platform; ship one set of glyphs/curves per mode.
- Depends on: a11y (06) for roles, asset pipeline (04) for icons, motion scheduler hooks (framework/core).

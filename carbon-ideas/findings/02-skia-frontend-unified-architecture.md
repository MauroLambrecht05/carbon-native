# Unified Skia + Frontend Architectures: A Cross-Framework Technical Survey

## 0. The core question

A "frontend framework" historically means *DOM + CSS + JS engine + compositor* delivered as a browser. The recent industry move is to **delete the browser** while keeping the developer ergonomics of a declarative tree, styles, and reactive state. Every framework in this survey converges on the same shape — single OS process, shared memory between language frontend and renderer, no IPC bridge:

```
+---------------------------------------------------------------+
|  Application (declarative tree, components, signals/hooks)    |
+---------------------------------------------------------------+
|  Reactivity  (VDOM diff | fine-grained signals | recompose)   |
+---------------------------------------------------------------+
|  Layout       (flexbox/grid/constraints)                      |
+---------------------------------------------------------------+
|  Style        (cascade / direct / theme tokens)               |
+---------------------------------------------------------------+
|  Paint / Scene graph  (display list, layer tree)              |
+---------------------------------------------------------------+
|  2D Renderer (Skia, Impeller, Vello)                          |
+---------------------------------------------------------------+
|  GPU API     (Metal, Vulkan, D3D12, OpenGL, WebGPU/wgpu)      |
+---------------------------------------------------------------+
|  Event loop / surface (winit, tao, Flutter shell, NSView ...) |
+---------------------------------------------------------------+
```

## 1. Flutter — the canonical Skia-first model

Flutter is the existence proof that you can ship a real cross-platform UI framework with no DOM and no platform widgets.

### Three trees, one direction

```
Widget tree         (immutable config, rebuilt freely)
   |  inflate
   v
Element tree        (mutable, persistent, owns lifecycle, the diff anchor)
   |  attach
   v
RenderObject tree   (layout + paint, persistent unless type changes)
   |  paint()
   v
Layer tree          (retained scene graph: TransformLayer, ClipRectLayer, PictureLayer, OpacityLayer)
   |  rasterize
   v
Skia / Impeller     (GPU draw)
```

- **Widget**: a config value, e.g. `Container(child: Text("hi"))`. Cheap to recreate.
- **Element**: React-like reconciler node; decides whether a Widget rebuild updates or replaces its RenderObject.
- **RenderObject**: implements `performLayout()` and `paint(PaintingContext, Offset)`.
- **Layer**: PictureLayer holds an `SkPicture` — a serialized Skia draw list.

### Decoupled phases

Each frame: **Build → Layout → Paint → Composite/raster**. Layout uses constraints-go-down, sizes-go-up; single pass, no reflow loops. **Layout never touches the GPU; paint never measures.** They share RenderObject identity but not work.

### Skia → Impeller

Original Flutter linked Skia. First-use shader compilation jank drove the Impeller rewrite, which precompiles all shaders at engine build time, targets Metal/Vulkan natively, and uses Stencil-then-Cover for paths. Crucially, the Dart-facing `Canvas`/`Path`/`Paint` API is unchanged — **the renderer is a swappable layer below the scene graph**. Architectural lesson: design the paint API as a stable abstraction so you can replace the rasterizer.

Repos: `github.com/flutter/engine`, `github.com/flutter/flutter`.

## 2. Jetpack Compose & Compose Multiplatform

A Kotlin compiler plugin transforms `@Composable` functions into calls into a runtime "Composer" that maintains a **slot table**.

### Slot table = positional memoization

Flat, gap-buffer-like structure indexed by source position. Every `@Composable` invocation reads/writes slots at its call site:

- **No virtual DOM** — the slot table *is* the persistent state.
- **Skipping** — equal inputs let the composer fast-forward over a slot range.
- **Positional remember()** — `remember { mutableStateOf(0) }` is just slot reads.

Mutating `MutableState` triggers `recompose` of the smallest enclosing recomposition scope. Conceptually similar to Solid's reactive scopes, but driven by compiler-inserted snapshot reads.

### LayoutNode tree

`ComposeNode` / `ReusableComposeNode` builds a **LayoutNode** tree (Flutter's RenderObject equivalent). LayoutNodes implement `MeasurePolicy` and `DrawModifierNode`.

### Drawing: skiko on desktop

- Android: HWUI / Skia via `android.graphics.Canvas`.
- Desktop / iOS / Web (Compose Multiplatform): **Skiko** — JetBrains's Kotlin/Native + JNI wrapper around Skia. JVM and Skia share the process; Kotlin `Canvas` calls translate directly to `SkCanvas` calls.

Repos: `github.com/JetBrains/skiko`, `github.com/JetBrains/compose-multiplatform`.

Takeaway: **a slot table is a high-performance alternative to VDOM** that maps cleanly onto fine-grained reactivity.

## 3. React Native Skia (Shopify)

The most aggressive React-flavored deletion of the bridge.

### JSI host objects

Old RN's bridge was an async JSON queue. JSI replaces it with **synchronous C++ host objects** exposed to the JS VM (Hermes/JSC). React Native Skia registers `SkCanvas`, `SkPath`, `SkPaint`, `SkImage` as JSI host objects: `canvas.drawCircle(...)` is a direct C++ method call in the same thread. No serialization.

### Declarative tree → Skia ops

```jsx
<Canvas style={{ flex: 1 }}>
  <Circle cx={100} cy={100} r={40} color="tomato" />
  <Path path={p} color="lightblue" style="stroke" strokeWidth={4} />
</Canvas>
```

A custom React reconciler produces a Skia draw tree (not host views). Each frame the reconciler walks it and issues `SkCanvas` commands.

### UI thread via Reanimated

Reanimated worklets are JS functions whose AST is serialized and rehydrated on the UI thread's JS runtime. `useSharedValue` plus worklets keep 60/120fps animation off the JS thread.

Repo: `github.com/Shopify/react-native-skia`.

Lesson: **JSI-style synchronous host objects are the simplest in-process bridge** between a scripting language and a renderer — far simpler than message queues.

## 4. Servo + Blitz (Dioxus) — a browser engine without a browser

Closest analog to "web framework, no browser."

### Stylo

`servo/stylo` is Servo's CSS engine extracted as a reusable Rust crate (Firefox actually ships it). Selector matching with Bloom filters, full CSS cascade, computed/used/actual value resolution, parallel restyle via Rayon. Independent of layout: you implement a trait describing your tree and Stylo gives you computed styles.

### Taffy

`DioxusLabs/taffy` — pure-Rust layout implementing CSS Flexbox, Grid, and a "block" mode. Spiritual successor to Facebook's Yoga (C++, flexbox only). Used by Dioxus, Bevy UI, Zed, Lapce.

### Blitz

```
HTML+CSS  ->  html5ever parser
              |
              v
            DOM-ish tree (blitz-dom)
              |
        +-----+-------+
        |             |
        v             v
      stylo         taffy        (parallel: style + layout)
        |             |
        +------+------+
               |
               v
        anyrender-vello   (Vello GPU rasterizer over wgpu)
        anyrender-cpu     (tiny-skia CPU fallback)
```

A standalone HTML/CSS rendering engine in ~2MB, no V8, no Blink. Dioxus mounts its VDOM directly into Blitz's DOM, getting React-style components rendered via wgpu.

This is the most relevant pattern: **web-platform building blocks are now individually consumable Rust crates**. You don't have to take Chromium as a monolith.

Repos: `github.com/DioxusLabs/blitz`, `github.com/servo/stylo`, `github.com/DioxusLabs/taffy`, `github.com/linebender/vello`.

## 5. Makepad, Slint, egui

- **Makepad** — Rust-like Live DSL, custom fragment shader per widget (shader-first UI), GPU-only, no Skia. `github.com/makepad/makepad`.
- **Slint** — declarative `.slint` markup compiled to Rust/C++/JS, retained-mode scene graph, pluggable renderers (software/Skia/femtovg/wgpu), works on `no_std` MCUs. `github.com/slint-ui/slint`.
- **egui** — pure immediate mode: `ui.button("ok")` each frame produces a tessellated mesh; eframe/wgpu paints it. Trivial to embed in game engines. `github.com/emilk/egui`.

The spectrum: **immediate mode (egui) ↔ retained scene graph (Slint, Flutter) ↔ shader-per-widget (Makepad)**. Pick by where the cost lives.

## 6. Building blocks (à la carte)

| Layer            | Options |
|------------------|---------|
| Event loop       | `winit` (de facto), `tao` (Tauri's fork), `glazier` (archived → Masonry) |
| Window/surface   | `raw-window-handle`, `softbuffer` (CPU) |
| GPU abstraction  | `wgpu`, `ash` (Vulkan), `metal-rs`, Skia's own GPU backends |
| 2D renderer      | **Skia** (C++), **Impeller**, **Vello** (Rust/GPU compute), `tiny-skia` (CPU), `femtovg`, `lyon` (tessellator) |
| Text shaping     | **HarfBuzz**, `rustybuzz`, `swash` |
| Text layout      | Skia's `SkParagraph`, `cosmic-text`, `parley` |
| Layout solver    | **Taffy** (flex/grid/block), **Yoga**, `morphorm`, `cassowary` |
| Style engine     | **Stylo** (full CSS), `lightningcss`, custom token systems |
| Reactivity       | Signals (Solid, `leptos_reactive`, `reactively`), VDOM (React, Dioxus), incremental (`salsa`, `adapton`) |
| Accessibility    | **AccessKit** (cross-platform a11y → AT-SPI/UIA/AX) |

### Vello deserves a callout

`linebender/vello` implements 2D vector graphics as a **GPU compute pipeline**: paths aren't tessellated on CPU; compute shaders flatten curves, build a sparse "wide tile" representation, and shade fragments. It's the renderer behind Blitz and Xilem. Skia is still the safer default (mature, vast feature set, great text); Vello is compelling if you want to stay 100% Rust+wgpu and avoid C++.

## 7. Recommended layered architecture for a unified runtime

```
+---------------------------------------------------------------+
|  Authoring layer                                              |
|  - JSX components, signals, lifecycle hooks                   |
|  - draw {} blocks compiled to renderer ops at build time      |
|  - on { }   event blocks compiled to native handlers          |
+---------------------------------------------------------------+
|  Reactive layer  (solid-style fine-grained signals)           |
|  - createSignal / createEffect / createMemo                   |
|  - native-signal: shared memory cell with Rust core           |
|  - scheduler: microtask flush, frame-aligned commit           |
+---------------------------------------------------------------+
|  Component / scene-graph layer                                |
|  - mount() walks JSX -> SceneNode tree (retained)             |
|  - SceneNode = { transform, layout, draw_list, children }     |
|  - boundaries / context / suspense live here                  |
+---------------------------------------------------------------+
|  Layout layer  (Taffy)                                        |
+---------------------------------------------------------------+
|  Style layer   (theme tokens, optional Stylo for real CSS)    |
+---------------------------------------------------------------+
|  Paint / display-list layer                                   |
|  - per SceneNode emits a Vec<DrawOp>                          |
|  - layer tree with clip / opacity / transform / picture nodes |
+---------------------------------------------------------------+
|  Renderer adapter trait                                       |
|  - trait Renderer { fn submit(&self, scene: &Scene); }        |
|  - implementations: Skia, Vello, tiny-skia (CPU)              |
+---------------------------------------------------------------+
|  GPU surface (wgpu) + event loop (winit) + a11y (AccessKit)   |
+---------------------------------------------------------------+
```

### Frame loop

```
winit Event::RedrawRequested
  -> reactive scheduler.flush()        // run pending effects
  -> if scene dirty:
       layout.compute(root, viewport)  // taffy
       paint.rebuild_dirty(root)       // emit DrawOps
  -> renderer.submit(scene)            // skia/vello records GPU cmds
  -> surface.present()
```

Two invariants:

1. **The reactive system is the only mutator of scene state.** Guarantees the dirty flag is correct.
2. **Paint is pure.** Same SceneNode → same DrawOps. Lets you cache picture layers and only repaint dirty subtrees.

## 8. Why SolidJS-style fine-grained reactivity is the right choice

A VDOM (React, Vue 2, classic Dioxus) is rebuilt every render and diffed. To turn it into Skia draw calls you must run components, build the new VDOM, diff, translate the diff into mutations on the retained scene graph, then repaint. Steps 2–4 are **pure overhead** when the renderer is Skia: there is no DOM to commit to. The diff exists only because the framework can't tell which fields actually changed.

Solid-style fine-grained reactivity inverts this:

- Component functions run **once** at mount; they build the SceneNode tree directly.
- Reactive expressions like `<Text value={count()} />` are wrapped at compile time in `createEffect`s subscribing to exactly the signals they read.
- When `count` changes, **only the effect that wrote that property re-runs**, calling `sceneNode.text = newValue` on the existing node.
- Scene graph mutated point-wise. No diffing.

```
JSX:        <Rect x={x()} y={y()} fill={color()} />

Compiles to:
  const node = scene.createRect();
  effect(() => { node.x = x(); });
  effect(() => { node.y = y(); });
  effect(() => { node.fill = color(); });
```

Each effect is a 3-line subscription. Runtime cost per signal change is O(properties depending on it) — usually 1.

Compare RN Skia, which reconciles a Skia-flavored fiber tree on every state change. Solid's model is strictly simpler and faster, and it is what Linebender's Xilem (React-style API on Vello) independently arrived at.

### Lock-in decisions

1. **Renderer adapter trait** — keep the rasterizer swappable (Flutter's Skia → Impeller migration is the precedent; you'd want the same option for Skia → Vello later).
2. **Adopt Taffy** rather than rolling a custom flexbox.
3. **Use AccessKit from day one** — accessibility cannot be retrofitted onto a Skia canvas; the scene graph must carry semantic roles in parallel with paint info.
4. **Resist adding a VDOM layer.** The single biggest mistake possible given fine-grained reactivity already works.
5. **Stylo only if real CSS becomes a requirement.** Otherwise design tokens + signals subsume 90% of CSS at a fraction of the complexity.

## 9. Summary table

| Framework        | Lang     | Reactivity | Layout | Style | Renderer | Process |
|------------------|----------|------------|--------|-------|----------|---------|
| Flutter          | Dart     | InheritedWidget + setState | Custom RenderObject | Theme/Widget | Skia → Impeller | Single, embedded engine |
| Compose Android  | Kotlin   | Slot table + snapshots | LayoutNode | Modifier | HWUI/Skia | Single JVM |
| Compose Desktop  | Kotlin   | Slot table | LayoutNode | Modifier | Skiko (Skia) | Single JVM |
| RN Skia          | JS+C++   | React VDOM | Yoga | RN styles | Skia via JSI | Single, JS+UI threads |
| Blitz / Dioxus   | Rust     | Dioxus VDOM | Taffy | Stylo (CSS) | Vello / wgpu | Single, all Rust |
| Slint            | DSL+Rust | Property bindings | Custom | DSL props | Skia/femtovg/SW | Single |
| Makepad          | Rust DSL | Live signals | Custom | Shader DSL | Custom GPU | Single |
| egui             | Rust     | Immediate mode | Linear | Inline | Custom mesh+wgpu | Single |
| SwiftUI          | Swift    | @State / Combine | Custom | Modifiers | Core Animation/Metal | Single |

## 10. References

- Flutter engine — https://github.com/flutter/engine
- Flutter framework — https://github.com/flutter/flutter
- Impeller design — https://docs.flutter.dev/perf/impeller
- Compose runtime (slot table) — https://android.googlesource.com/platform/frameworks/support/+/androidx-main/compose/runtime/
- Skiko — https://github.com/JetBrains/skiko
- Compose Multiplatform — https://github.com/JetBrains/compose-multiplatform
- React Native Skia — https://github.com/Shopify/react-native-skia
- Reanimated — https://github.com/software-mansion/react-native-reanimated
- Servo Stylo — https://github.com/servo/stylo
- Taffy — https://github.com/DioxusLabs/taffy
- Blitz — https://github.com/DioxusLabs/blitz
- Dioxus — https://github.com/DioxusLabs/dioxus
- Vello — https://github.com/linebender/vello
- Xilem — https://github.com/linebender/xilem
- Parley — https://github.com/linebender/parley
- cosmic-text — https://github.com/pop-os/cosmic-text
- Slint — https://github.com/slint-ui/slint
- Makepad — https://github.com/makepad/makepad
- egui — https://github.com/emilk/egui
- AccessKit — https://github.com/AccessKit/accesskit
- winit — https://github.com/rust-windowing/winit
- wgpu — https://github.com/gfx-rs/wgpu
- SolidJS reactivity — https://www.solidjs.com/guides/reactivity
- Salsa — https://github.com/salsa-rs/salsa

# Carbon Framework

A custom UI framework that replaces Solid.js as the rendering, reactivity,
and component layer for Carbon apps. Built on top of the Carbon DSL — same
syntax extensions, but applied to a runtime that targets the engine
directly instead of going through Solid.

Working name: **Char** (carbon → char).

## Why a custom framework?

Solid is excellent, but it was designed for the DOM. Running it through
`solid-js/universal` gets us most of the way, but we keep paying for
abstractions that don't earn their keep against a Skia-only renderer:

1. **Two-tree problem.** Solid maintains its own reactive node tree; the
   engine maintains its own scene graph. Every prop change crosses the
   boundary even when both sides agree on the shape. A native-first
   reactivity system can write straight into the scene graph.
2. **String-keyed elements.** `createElement("View", ...)` then a
   universal renderer maps the string to a native node. The framework
   can skip the string, since component names are statically known.
3. **Layout reconvergence.** Solid doesn't know about layout. Yoga/Taffy
   runs in the engine and computes geometry, but the framework has no
   way to express layout dependencies in the reactive graph, so layout
   thrash is invisible to it.
4. **Cross-thread reactivity.** Plugin signals (`native signal`) cross
   the FFI boundary on every update. With our own scheduler we can
   coalesce updates per frame and keep the UI thread idle when the data
   is changing faster than 60Hz.
5. **Lifecycle granularity.** Solid's `onCleanup` is component-scoped.
   Native handles often want a finer-grained scope (a draw pass, a
   gesture, an animation). A framework owns its own lifecycle hooks.

The DSL stays the same — `native fn`, `native signal`, `draw`, `on`,
`@needs`, `using`. The framework is what those constructs lower **into**.

## What stays, what changes

| Concern | Solid path | Char path |
|---|---|---|
| Reactivity | `createSignal` / `createMemo` / `createEffect` | `signal` / `derive` / `effect`, frame-batched |
| Components | functions returning JSX | functions returning a `Node` (typed scene-graph nodes) |
| Renderer | universal renderer → `@carbon/runtime` | direct scene-graph mutation, no intermediate VNode |
| Layout | external (engine) | first-class, dependency-tracked alongside reactivity |
| Effects | per-component | per-frame, per-pass, per-component scopes |
| Plugin events | manual `listen` | scheduler-coalesced `native signal` |
| Drawing | tree of `<View>` | scene nodes + `draw` blocks compiled to op lists |

## What stays the same for users

- Same `.tsx` files, same DSL.
- Same `carbon.config.ts`, plugins folder, `@needs` decorators.
- Same Babel pipeline — Char ships its own `babel-preset-char` that
  replaces `babel-preset-solid` in the chain.
- Same plugin manifests and type generation.

## Folder layout

```
framework/
├─ README.md                       # this file
├─ docs/
│  ├─ 01-component-model.md
│  ├─ 02-reactivity.md
│  ├─ 03-rendering.md
│  ├─ 04-layout.md
│  ├─ 05-lifecycle.md
│  └─ 06-comparison-with-solid.md
├─ core/                           # the framework package
│  └─ src/
│     ├─ index.ts
│     ├─ reactivity/               # signal, derive, effect, scheduler
│     ├─ components/               # component, props, context, slots
│     ├─ renderer/                 # scene-graph commit, draw lists
│     └─ layout/                   # taffy bridge, dependency tracking
└─ examples/
   └─ counter-app/                 # the SDK example, ported to Char
```

## Status

Spec + scaffolding only — no implementation yet. The folder exists to
hold design notes and stub the public API surface so we can iterate on
the boundary between framework, DSL, and runtime before writing real code.

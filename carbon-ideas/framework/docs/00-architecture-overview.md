# Architecture Overview

Char is a reactive UI framework that targets the Carbon engine directly.
Unlike DOM-oriented frameworks, it has no virtual tree, no string-keyed
elements, and no layout-by-cascading-rules. The engine — Skia + Taffy +
plugin host, written in Rust — owns the scene graph and the layout
algorithm; Char owns the JS-side reactive graph and the schedule that
drives mutations into the engine.

This file is the map of the rest of `docs/`. Read sequentially or jump.

## Layered model

```
                ┌────────────────────────────────────────┐
   user TSX ─►  │  Babel: dsl-babel + babel-preset-char  │
                └────────────────────────────────────────┘
                                  │
                                  ▼
       ┌────────────────────────────────────────────────────┐
       │                  @carbon/char                      │
       │                                                    │
       │   ┌──────────────────────────────────────────┐     │
       │   │           jsx-runtime                    │     │
       │   └──────────────────────────────────────────┘     │
       │             │                                      │
       │             ▼                                      │
       │   ┌──────────────────────────────────────────┐     │
       │   │   renderer (mount, bind, scene-graph)    │     │
       │   └──────────────────────────────────────────┘     │
       │       │             │                              │
       │       ▼             ▼                              │
       │   ┌────────────────────┐  ┌──────────────────┐     │
       │   │  reactivity        │  │  lifecycle       │     │
       │   │  (signals, derive, │  │  (scopes, hooks) │     │
       │   │  effect, scheduler)│  └──────────────────┘     │
       │   └────────────────────┘                           │
       │                              ▲                     │
       │                              │ host adapter        │
       │                              ▼                     │
       └─────────────────── runtime/host ────────────────────┘
                                  │
                                  ▼
                    ┌─────────────────────────────┐
                    │   @carbon/runtime (FFI)     │
                    │   ↕ engine (Rust + Skia)    │
                    └─────────────────────────────┘
```

## What each layer owns

- **jsx-runtime**: turns `<View>...</View>` into element-constructor calls.
  No diffing; a JSX node is a one-shot scene-graph mutation.
- **renderer**: maps element constructors into engine nodes; binds reactive
  prop values to engine-side setters via the bind layer.
- **reactivity**: the dependency graph. push-pull marking, frame-aligned
  scheduling, priority lanes.
- **lifecycle**: scope tree (app / component / frame / pass / gesture);
  cleanup ordering; the public hooks (`onMount`, `onCleanup`, `onFrame`,
  `onLayout`, `onVisibilityChange`).
- **runtime/host**: the seam to the engine. Implementations come from
  `@carbon/runtime` in production and `MockHost` in tests.

## Document index

| # | File | Topic |
|---|---|---|
| 00 | this | the map |
| 01 | [01-component-model.md](./01-component-model.md) | functions, built-in nodes, slots, refs |
| 02 | [02-reactivity.md](./02-reactivity.md) | signal, derive, effect, untrack, batch |
| 03 | [03-reactivity-internals.md](./03-reactivity-internals.md) | dependency graph algorithms, glitch-free recompute |
| 04 | [04-scheduler.md](./04-scheduler.md) | frame phases, lanes, coalescing |
| 05 | [05-rendering.md](./05-rendering.md) | mount, bind, control flow, draw lists |
| 06 | [06-layout.md](./06-layout.md) | Taffy bridge, useBox, post-layout phase |
| 07 | [07-lifecycle.md](./07-lifecycle.md) | scopes, hooks, async cancellation |
| 08 | [08-native-signals.md](./08-native-signals.md) | host channels, coalescing strategies, errors |
| 09 | [09-stores.md](./09-stores.md) | nested-state primitive (opt-in) |
| 10 | [10-jsx-runtime.md](./10-jsx-runtime.md) | jsx, jsxs, Fragment, JSX namespace |
| 11 | [11-refs-and-imperative.md](./11-refs-and-imperative.md) | ref API, escape hatches |
| 12 | [12-dsl-integration.md](./12-dsl-integration.md) | what the DSL lowers into Char |
| 13 | [13-babel-preset.md](./13-babel-preset.md) | preset internals, pass order |
| 14 | [14-versioning.md](./14-versioning.md) | compatibility matrix |
| 15 | [15-comparison-with-solid.md](./15-comparison-with-solid.md) | refreshed comparison |

## The five non-obvious decisions

These are the choices a senior framework engineer would interrogate. Each
gets a section in its own doc; here's the executive summary.

1. **Push-pull, eager-write, frame-deferred-effects.**
   Writes change the value immediately. Effects run on the next scheduler
   drain. Diamond reads validate by walking the parent chain. Same model as
   Solid; we picked it for the same reasons (glitch-freeness without an O(N)
   topological sort) — see `03-reactivity-internals.md`.

2. **No virtual DOM. The component body runs once.**
   Conditionals and lists are explicit components (`Show`, `For`, `Index`,
   `Switch`/`Match`). The cost is you can't write `if` in the JSX body; the
   benefit is a 1:1 map between user code and engine nodes — every render
   write is a single FFI call to a known setter.

3. **Per-prop, per-style-key reactive subscriptions.**
   `babel-preset-char` rewrites reactive prop expressions as accessors. The
   renderer opens one `effect` per prop. Changing `padding` doesn't touch
   `flexDirection`. This is what makes Char's native-first claim concrete.

4. **Scheduler owns lanes, the framework owns coalescing of native signals.**
   We don't mix scheduler priority with native-signal merging; lanes are
   *when*, coalescing is *what gets through*. They compose: a `throttle`
   native signal lands in `normal` lane on the throttled frames.

5. **Multiple lifecycle scopes, all under one tree.**
   Scopes are not just for components. `frameScope`, `passScope`,
   `gestureScope` reuse the same Scope class with different disposal
   triggers. This is how `using fh = await ...` and `draw` blocks plug in
   without a separate cleanup mechanism.

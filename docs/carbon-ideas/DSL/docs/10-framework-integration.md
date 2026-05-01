# Framework Integration

The DSL was designed against Solid first, but the Carbon project's
long-term reactive layer is `Char` — a Solid-style API with a
frame-aligned scheduler and direct scene-graph mutation, living in
`framework/`. This file documents how the DSL composes with both, and
what the contract is when a third reactive layer is added.

## The contract

The DSL's lowered output depends on four runtime symbols:

1. `nativeSignal(channel, initial)` — returns a reactive signal-like
   accessor.
2. `listen(channel, fn)` — subscribes to an event channel; returns a
   disposer.
3. `onCleanup(fn)` — registers a cleanup with the enclosing reactive
   scope (component / effect).
4. `createSignal<T>(initial)` — for cases where the DSL needs to
   create a plain reactive cell (currently only used as a fallback if
   `nativeSignal` is unavailable; in normal use the DSL emits
   `nativeSignal` directly).

The DSL plugin imports these from a configurable target:

```js
{
  // babel.config.js
  plugins: [
    ["@carbon/dsl-babel", {
      runtime: "char",          // or "solid"
    }],
  ],
}
```

`runtime: "solid"` resolves to:

- `nativeSignal`, `listen` from `@carbon/runtime`
- `onCleanup`, `createSignal` from `solid-js`

`runtime: "char"` resolves to:

- everything from `@carbon/char` (which re-exports its own
  `nativeSignal` / `listen` / `onCleanup`)

The visitors do not branch on the choice; only the import-injection
helper (`imports.ts`) reads it.

## Where the DSL plugin sits in the preset chain

For Solid:

```
@carbon/dsl-babel → babel-preset-solid → @babel/preset-env
```

For Char:

```
@carbon/dsl-babel → babel-preset-char → @babel/preset-env
```

`babel-preset-char` (lives in `framework/`) is responsible for:

- Char's JSX transform (different from Solid's; targets the engine's
  scene-graph node API).
- Char's reactivity-tracking transform (similar to Solid's, but
  frame-scheduled).

The DSL must run *before* the framework preset so that:

- JSX inside `draw` blocks (which we reject) is still literal JSX.
- The framework preset doesn't get a chance to wrap our `__drawList`
  call in a reactive memo before we've decided whether to.

## What `babel-preset-char` does about the DSL

Nothing. The DSL plugin is independent. The only point of contact is
the `runtime: "char"` config flag which switches the imported symbol
names. From Char's perspective, the DSL just emits ordinary Char code.

## Symbol parity

| Symbol | Solid | Char |
|---|---|---|
| `nativeSignal` | `@carbon/runtime` | `@carbon/char` (proxies to `@carbon/runtime`) |
| `listen` | `@carbon/runtime` | `@carbon/char` |
| `onCleanup` | `solid-js` | `@carbon/char` |
| `createSignal` | `solid-js` | `@carbon/char` (named `signal` — the DSL aliases) |

The DSL emits `import { signal as createSignal } from "@carbon/char"` in
char mode so the lowered code reads identically across runtimes.

## Lifecycle alignment

`on` blocks lower to `onCleanup(listen(...))`. Both Solid and Char's
`onCleanup` schedule their callbacks when the enclosing component
unmounts. The DSL doesn't need to know how either runtime implements
cleanup — it relies on the published API.

Char's frame-aligned scheduler means signals fire at most once per
frame. `nativeSignal` in Char buffers high-frequency events and
collapses them per frame; this is invisible to DSL-emitted code.

## Component shape

For Solid, components are functions returning JSX trees that compile to
`createComponent` calls.

For Char, components are functions returning `Node` (a typed handle to
a scene-graph node). JSX still compiles in source — Char's transform
emits the engine bindings.

The DSL doesn't care about component shape. Its concern is:

- `on` blocks need an enclosing function scope. Both runtimes give us
  that.
- `draw` blocks lower to ordinary functions returning a
  `DrawList`. Both runtimes know how to mount a `DrawList`.

## Adding a third runtime

The hooks the DSL needs:

- A way to import `nativeSignal`, `listen`, `onCleanup`, `signal`.
- A way to mount a `DrawList` (the runtime decides; the DSL emits a
  `__drawList(...)` call).
- A way to receive `AssetHandle` (the runtime's asset module exports
  an opaque handle type).

That's it. A new runtime adds its name to the `runtime` config flag's
allowed values and provides the symbols. No DSL changes required.

## Runtime-agnostic test harness

The fixture tests in `babel-plugin/__fixtures__/` are run against both
`runtime: "solid"` and `runtime: "char"`. The expected outputs differ
only in import sources; the visitors are exercised the same way in
both. This is how we maintain the runtime-parity property as the
plugin evolves.

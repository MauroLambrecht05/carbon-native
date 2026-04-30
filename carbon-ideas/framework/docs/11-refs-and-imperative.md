# Refs and Imperative Escape Hatches

Char is reactive end-to-end, but engine handles are real, the FFI is
real, and sometimes you need to drop into imperative code. Refs are
the supported way to do that.

## Ref shape

```ts
type Ref<T> =
  | ((node: T) => void)
  | { current: T | null };
```

The renderer's `bindRef` handles both. The framework calls the
function ref / writes `ref.current` once, after node construction and
before mount hooks fire.

## When to use a ref

- You need to call an imperative method on a node from outside (e.g.
  `inputNode.focus()`).
- You're integrating with a third-party library that owns DOM-style
  refs.
- You're using `useBox`, which exposes its `bind` method as a ref
  callback.
- You're attaching a gesture detector that needs the engine handle.

## When *not* to use a ref

- To trigger a re-render — there is no re-render. Mutate a signal.
- To read a child's state — pass it down through a signal or context.
- To "imperatively update" a property — use a reactive prop binding.

If you find yourself reaching for a ref to update properties, a
signal will almost always be more correct.

## useBox

`useBox()` returns an accessor with a `bind` method:

```tsx
const box = useBox();
<View ref={box.bind} />
// later
box().w; // measured width
```

`.bind` is callable so it works as a ref. Once attached, the
post-layout effect updates the box signal each frame the engine
remeasures.

## Imperative API on built-in node classes

Each scene-graph class exposes setters that mirror the engine API:

```ts
const node = ViewNode.create();
node.setStyle("padding", 16);
node.appendChild(otherNode);
```

Apps don't usually call these directly — JSX produces the same
mutations through bind. But they exist, are public, and tests/devtools
may use them.

## Escape hatch: getHost()

The lowest level. Returns the installed `Host` and lets you do
anything the framework can. We don't recommend it for app code — using
it bypasses the scope tree, and you become responsible for cleanup.
It's available because frameworks that don't have a back door slowly
collect the wrong abstractions.

```ts
import { getHost } from "@carbon/char";

const handle = getHost().createNode("View");
// you now own this node; you must call destroyNode(handle) yourself
```

If you find yourself reaching for `getHost()`, file an issue — it's a
sign the framework should grow a higher-level API.

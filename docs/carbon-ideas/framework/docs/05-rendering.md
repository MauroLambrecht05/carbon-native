# Rendering

Mount-once. No virtual DOM. No diffing. The component body builds a
scene-graph subtree directly via `createElement` calls in the
`renderer/` package; reactive props open small effects that subscribe
single engine setters to the signals they depend on.

## Mount

```ts
import { mount } from "@carbon/char";

const handle = mount(App, { root: "root" });
// later:
handle.unmount();
```

What happens:

1. `mount` opens an **app scope** (root of the scope tree).
2. It runs `App({})` inside that scope. The body builds a subtree of
   engine nodes via the JSX runtime.
3. The produced root Node is appended to the engine's root surface.
4. The scheduler attaches to the host's frame driver.
5. After the first paint signal, mount hooks fire (`onMount`).

Subsequent updates are not function calls — they are individual
property writes triggered by the reactivity system.

## bind layer

`renderer/bind.ts`. Three primitives:

- `bindReactive(value, set)` — if `value` is a function, open an effect
  that reads it and calls `set(...)` on each evaluation. Otherwise call
  `set(value)` once.
- `bindStyle(node, style)` — if `style` is a plain object, call
  `bindReactive` per key (one effect per style property!). If it's a
  function, open one effect for the whole object and diff prev/next
  keys to clear removed ones.
- `bindTextChildren(node, children)` — coerce children to a single
  string, subscribe each interpolated segment.

This is what makes "fine-grained reactivity" *fine-grained at the FFI
seam*. Changing `padding` inside a style object touches one engine
setter, not the whole style.

## How a JSX expression becomes a write

```tsx
<Text style={{ color: () => theme().accent }}>Hello, {() => props.name}</Text>
```

After `babel-preset-char` and `@babel/plugin-transform-react-jsx`:

```js
jsx(Text, {
  style: { color: () => theme().accent },
  children: ["Hello, ", () => props.name],
});
```

`jsx(Text, props)` calls `createElement("Text", props)`:

1. Construct a `TextNode` (host `createNode("Text")` → opaque handle).
2. `bindStyle(node, props.style)` walks keys; for `color` it sees a
   function and opens `effect(() => node.setStyle("color", theme().accent))`.
3. `bindTextChildren(node, props.children)` opens a single effect that
   joins both segments and writes `node.setContent(...)` once.
4. Returns the `TextNode`.

Three effects. Each reads exactly one signal (theme, props.name). The
scheduler runs them on next drain; each setter is one FFI call.

## Conditional rendering — Show / Switch / Match

`if` in the body would only run once. To branch, use `<Show>`:

```tsx
<Show when={() => count() > 5} fallback={<Text>too few</Text>}>
  <Text>plenty</Text>
</Show>
```

Implementation: `<Show>` returns a slot View. An effect tracks the
predicate. When it flips:

1. Tear down the previous branch's component scope (which destroys
   nodes and effects).
2. Build the new branch in a fresh component scope.
3. Attach the new node to the slot.

Branches do **not** persist when off. This matches user expectations
("hidden means destroyed"); a lifecycle that survives across hides is
what `Suspense` gives you, not `Show`.

`<Switch>` / `<Match>` is sugar over chained `<Show>`. `<Match>` is
not itself a component; it's a marker that `<Switch>` reads.

## List rendering — For / Index

```tsx
<For each={items} fallback={<Empty />}>
  {(item, i) => <Row item={item} index={i} />}
</For>
```

Keyed reconciliation. Each element gets its own component scope keyed
by `props.by(item, idx)` (default identity). When the list updates:

- Existing entries with matching keys are reused; their `index`
  accessor signal updates if their position changed.
- New entries get fresh scopes.
- Disappeared entries are torn down.

`<Index>` is the sibling for "interchangeable position-keyed items":
each slot keeps its component scope; only the *value* signal it sees
changes. Use `Index` for virtualised lists where item identity is
positional, `For` when each row has a stable id.

## Draw lists

`draw` blocks compile to `DrawList`s — flat arrays of ops the engine
paints in one call. Sibling DrawLists with the same parent are
merged into a single paint pass at commit time. This is what lets
sparkline points or terminal cells render at native speed without
node-graph overhead.

```tsx
<View>
  <Sparkline />   {/* DrawList, ~50 ops */}
  <Sparkline />   {/* DrawList, ~50 ops */}
  <Sparkline />   {/* DrawList, ~50 ops */}
</View>
```

At commit: one `paint(view, [op*150])` call.

The DSL's `__drawList(...)` factory returns a value; the JSX runtime
treats it like any other Node and the renderer wraps it in a
`<Draw ops={...}>` mount.

## Commit / paint

The framework doesn't see commit/paint. It marks subtrees dirty by
calling setters; the scheduler asks the host to lay out, then to
paint. The engine takes it from there.

## Visibility

The host reports per-node visibility. Effects scoped to hidden
subtrees pause:

- `onFrame` callbacks don't fire while hidden.
- Native signal updates queue without recomputing derives whose only
  consumers are inside the hidden subtree.
- Re-show fires a `dt = 16ms` first frame.

Long-lived overlays / inactive tabs become essentially free. See
[`07-lifecycle.md`](./07-lifecycle.md).

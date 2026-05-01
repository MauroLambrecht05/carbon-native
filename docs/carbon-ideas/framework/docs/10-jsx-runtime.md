# JSX Runtime

`@carbon/char/jsx-runtime` is the entry TypeScript resolves under
`jsxImportSource: "@carbon/char"`. It exposes:

- `jsx(type, props, key?)` — element factory for single-child elements.
- `jsxs(type, props, key?)` — multiple children. We alias `jsxs = jsx`
  because Char's renderer doesn't distinguish; the bind layer handles
  arrays and singletons uniformly.
- `Fragment` — symbol used for `<>...</>`. Our `jsx` returns the
  children list as-is when type is Fragment.
- `jsxDEV` — alias used by TypeScript's dev mode; same shape.

## How `<View ...>` becomes a Node

```tsx
<View style={{ padding: 16 }}>
  <Text>{() => count()}</Text>
</View>
```

After Babel:

```js
import { jsx } from "@carbon/char/jsx-runtime";
jsx(View, {
  style: { padding: 16 },
  children: jsx(Text, { children: () => count() }),
});
```

The runtime sees `type = "View"` (string) and dispatches to
`createElement("View", props)` which constructs a `ViewNode` and runs
the bind layer. `Text` follows the same path.

For function components:

```tsx
function Card(props) { return <View>...</View>; }
<Card title="hi" />
```

becomes:

```js
jsx(Card, { title: "hi" });
```

`type` is a function. `jsx`:

1. Opens a `component` scope nested under the active scope.
2. Calls `Card({ title: "hi" })` inside the scope.
3. Tags the produced Node with the scope so the parent can
   dispose-and-destroy when the component is removed.

## Element / function-component dispatch

```ts
function jsx(type, props, key) {
  if (type === Fragment) {
    return Array.isArray(props.children) ? props.children : [props.children];
  }
  if (typeof type === "string") return createElement(type, props);
  // Function component path
  const scope = createScope("component", currentScope());
  const node = runWithScope(scope, () => type(props));
  if (node) {
    scope.add(() => node.destroy());
    node.__scope = scope;
  }
  return node;
}
```

The framework does not expose component instances or hook fibers.
Identity for diffing comes from list keys (handled by `<For>`) — there
is nothing else to identify.

## JSX namespace

`jsx-runtime/jsx.ts` defines the JSX namespace TypeScript looks up.
Highlights:

```ts
namespace JSX {
  type Element = Node;
  type Children = Node | string | number | boolean | null | undefined
    | ReadonlyArray<Children> | (() => Children);

  interface IntrinsicElements {
    View: ViewProps;
    Text: TextProps;
    Image: ImageProps;
    Draw: DrawProps;
    Portal: PortalProps;
    Sheet: SheetProps;
  }
}
```

`Children` includes `() => Children` so reactive children type-check
without manual annotations. The Babel preset typically wraps reactive
expressions in arrows, so the user rarely sees the closure.

## Configuring TypeScript

```jsonc
{
  "compilerOptions": {
    "jsx": "preserve",
    "jsxImportSource": "@carbon/char"
  }
}
```

`preserve` because Babel does the JSX transform. If you bypass Babel
and rely on TypeScript directly (e.g. for type checking only), `jsx`
mode `"react-jsx"` works the same way — it imports from
`@carbon/char/jsx-runtime`.

## Configuring Babel

Use `babel-preset-char` (see [`13-babel-preset.md`](./13-babel-preset.md)).
The preset configures `@babel/plugin-transform-react-jsx` with:

```js
{ runtime: "automatic", importSource: "@carbon/char" }
```

You don't need to set `pragma` / `pragmaFrag` — automatic runtime is
strictly better for tree shaking and source maps.

## Ref propagation

`ref` is just another prop. The runtime hands the constructed node to
every ref by calling `bindRef(node, ref)` — supporting both function
refs and `{ current }` object refs. See
[`11-refs-and-imperative.md`](./11-refs-and-imperative.md).

## Children shapes

The renderer accepts:

- a single Node,
- an array of Nodes (and falsy / undefined entries are skipped),
- a function returning Node(s) — opens an effect, re-mounts on change,
- a primitive (string / number) — only valid as a child of `<Text>`.

Slot maps (`<Card>{{ header, body }}</Card>`) are recognised by the
preset and emitted as `children: { header, body }`. The receiving
component reads `props.children.header` directly.

## Fragments

`<>...</>` returns the children array. The renderer's `attachChildren`
flattens nested arrays at append time. Fragments are useful but rare —
most Char trees are explicit `<View>` containers because the engine
needs a node to lay out anything.

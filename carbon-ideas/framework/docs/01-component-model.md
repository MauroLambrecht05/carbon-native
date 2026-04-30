# Component Model

A component is `(props) => Node`. The function runs **once**, at mount,
and produces an engine-backed scene-graph subtree. Subsequent updates do
not re-run the function — they re-run the small effects that were opened
during the initial run, each of which writes to one engine setter.

This is a deliberate choice with sharp edges. See "Why no re-render"
below.

## Built-in nodes

| Tag | Class | Children | Purpose |
|---|---|---|---|
| `<View>` | `ViewNode` | any | flex / grid container |
| `<Text>` | `TextNode` | strings, signals of strings | text run |
| `<Image>` | `ImageNode` | none | bitmap / vector image |
| `<Draw>` | `DrawNode` | none | embed a `DrawList` (output of a DSL `draw` block) |
| `<Portal>` | `PortalNode` | any | re-parent into another surface |
| `<Sheet>` | `SheetNode` | any | top-level surface (window, popover) |

These are not React components — they are direct constructors. The JSX
runtime maps the tag to `createElement(name, props)`, which calls into
the host immediately.

## Props

Props are a single object, passed positionally:

```tsx
function Greeting(props: { name: string }) {
  return <Text>Hello, {props.name}</Text>;
}
```

`babel-preset-char` rewrites `props.name` to `() => props.name` when it
appears in a JSX expression position, so the framework receives a
reactive accessor. Inside `<Text>` we open an effect that subscribes to
`props.name` and writes `setText(...)` on the engine node.

The user does not see the rewriting — `props` is a normal object,
`props.name` is a normal string at the call site. The rewriting only
affects the JSX expression itself.

## Why no re-render

A re-render model would require the component function to be pure (or
at least restartable). Char doesn't impose that. A component can:

- open `effect`s in its body and trust they live for the component's
  lifetime,
- allocate native handles in `onMount` and free them in `onCleanup`,
- spawn `frameScope`s without worrying about double-creation,

…because the body runs exactly once.

The trade-off: control flow has to be reactive. A bare `if` in the body
becomes a static decision at mount. To branch on a signal you reach
for `<Show>`, `<Switch>`/`<Match>`, or `<For>`/`<Index>`. See
[`05-rendering.md`](./05-rendering.md).

## Slots

Children may be a typed slot map:

```tsx
function Card(props: { children: { header: Node; body: Node } }) {
  return (
    <View>
      <View style={{ borderBottom: 1 }}>{props.children.header}</View>
      <View>{props.children.body}</View>
    </View>
  );
}

<Card>
  {{ header: <Text>title</Text>, body: <Text>content</Text> }}
</Card>
```

The Babel preset recognises object-literal children and emits the slot
map without any runtime adapter. There is no special `<Card.Header>`
component pattern.

## Refs

```tsx
import { useBox } from "@carbon/char";

function Resizable() {
  const box = useBox();
  return <View ref={box.bind}><Text>{() => `${box().w}×${box().h}`}</Text></View>;
}
```

A `ref` is a callback or a `{ current: T }` object. The renderer's bind
layer invokes it once with the constructed Node. See
[`11-refs-and-imperative.md`](./11-refs-and-imperative.md).

## Lifecycle hooks

```ts
import { onMount, onCleanup, onFrame, onLayout, onVisibilityChange } from "@carbon/char";

function Animated() {
  let t = 0;
  onMount(() => console.log("mounted"));
  onCleanup(() => console.log("unmounted"));
  onFrame((dt) => (t += dt));
  return <View />;
}
```

All hooks attach to the surrounding **scope**. Calling them outside a
scope throws — better a loud error than a silent leak. See
[`07-lifecycle.md`](./07-lifecycle.md).

## Composition with the DSL

`draw` blocks return `DrawList`s; the JSX runtime treats them like any
other Node:

```tsx
draw Underline({ w }: { w: number }) {
  rect(0, 0, w, 1, fill: "#7c5cff");
}

function Heading(props: { text: string }) {
  return (
    <View>
      <Text>{() => props.text}</Text>
      <Underline w={120} />
    </View>
  );
}
```

DSL `native fn`, `native signal`, `on`, `using`, `worker fn`, and
`asset` all keep working unchanged — they lower into `@carbon/char`
calls instead of Solid. See [`12-dsl-integration.md`](./12-dsl-integration.md).

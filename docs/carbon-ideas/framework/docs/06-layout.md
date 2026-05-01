# Layout

Layout is owned by the engine — Taffy, the Rust port of Yoga. Char's
job is to express layout dependencies in the reactive graph so the
scheduler knows when to ask for a layout pass and so consumers can
react to measured geometry.

## Style props are reactive at key granularity

```tsx
<View style={{
  flexDirection: "row",
  gap: 8,
  padding: () => theme().pad,
  background: "#1a1a1f",
}}>...</View>
```

Each key registers its own subscription via `bindStyle`. Updating
`theme()` only re-runs the `padding` effect, which calls
`host.setStyle(handle, "padding", value)`. Three properties are
inert — their setters fire once at mount and never again.

The engine receives one keyed style write per change. It marks the
node's box dirty internally and includes it in the next layout pass.

## Layout phases per frame

Repeated from the scheduler doc, with layout-specific framing:

```
1. drain reactive queue            mark nodes dirty
2. run layout-bound effects        may mark more nodes dirty
3. host.requestLayout()            engine performs Taffy on dirty subtrees
4. run post-layout effects         useBox subscribers, scroll-into-view
5. host.requestPaint()             engine builds the GPU command buffer
```

Phase 2 (lane `layout`) is where you put logic that *writes* to
layout-affecting style based on previous-frame measurements. Phase 4
(lane `post-layout`) is where you put logic that *reads* freshly
measured geometry.

## useBox

```ts
import { useBox } from "@carbon/char";

function Resizable() {
  const box = useBox();
  return (
    <View ref={box.bind}>
      <Text>{() => `${box().w} × ${box().h}`}</Text>
    </View>
  );
}
```

`useBox()` returns a callable accessor. `bind(node)` attaches the
accessor to a node — the framework opens a `post-layout` lane effect
that reads `host.measure(handle)` and writes it to a signal whose
equality compares the four box fields.

Reading `box()` inside another tracked context (a derive, an effect)
subscribes; it re-runs only when the box actually changes, not when
arbitrary other layout passes happen.

The `ref` API accepts `box.bind` because `BoxAccessor` exposes `bind`
as a callable; a `<View ref={...}>` invokes it with the constructed
node. See [`11-refs-and-imperative.md`](./11-refs-and-imperative.md).

## Why two lanes (layout vs post-layout)

A single "all layout effects" lane forces the framework to choose: run
before or after Taffy? The answer depends on the effect:

- An effect that *adjusts* a width based on the engine telling us the
  parent's width is post-layout (read first, then write next frame).
- An effect that *toggles* a layout-affecting class based on a signal
  is layout (write first, then engine lays out using the new class).

Same lane forces one to win. Two lanes let both work in the right
order — write before layout, read after.

## What layout doesn't do

- No CSS cascade. Style is per-node, no inheritance, no selectors.
- No string parsing. `gap: 8` is a number; `border: "1px solid red"`
  is rejected at the type system level. Use individual props.
- No measure-callback flicker. The engine measures once per frame; the
  framework reads, never re-asks during the same frame.

## Theming

Theming is a context value, not a stylesheet:

```tsx
const Theme = createContext({ accent: "#7c5cff", bg: "#0e0e10" });

function App() {
  return (
    <Theme.Provider value={{ accent: "#0bf", bg: "#000" }}>
      <Screen />
    </Theme.Provider>
  );
}

function Screen() {
  const t = useContext(Theme);
  return <View style={{ background: () => t.bg }}>...</View>;
}
```

Provider is a *function call site* on the active scope, not a
component. The JSX runtime understands `<Ctx.Provider>` as syntactic
sugar — it calls `Ctx.Provider(value, () => children)`.

## Animation

Animation is style writes per frame. The recipe:

```tsx
function Pulse() {
  const opacity = signal(1);
  onFrame((dt) => opacity.update((v) => 0.5 + 0.5 * Math.sin(performance.now() / 1000)));
  return <View style={{ opacity: () => opacity() }} />;
}
```

`onFrame` runs on each visible frame; it is paused while the node is
hidden. The scheduler's lane order ensures the write reaches the
engine before `requestLayout`/`requestPaint`.

For property-targeted animation (e.g. transform from A to B over T
seconds), build a small derive of an interpolated value off the frame
clock; you don't need a separate animation primitive.

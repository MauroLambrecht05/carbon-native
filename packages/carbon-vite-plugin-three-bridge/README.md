# carbon-vite-plugin-three-bridge

A Babel/Vite plugin that bridges JSX inside `<Canvas>` (from
`solid-three-fiber`) so you can author your three.js scene with
idiomatic JSX even though the rest of your app's JSX targets a
different renderer (`carbon-mini-runtime`).

## The problem it solves

`babel-preset-solid` accepts a `moduleName` option for its universal
JSX-runtime mode — every `<element>` in the file compiles to
`createElement(tag)` / `createComponent(comp, props)` against the
specified module. The option is **global per file**.

In a carbon-native app the file's `moduleName` is `"carbon-mini-runtime"`,
because outer JSX (`<view>`, `<text>`, `<canvas>`, etc.) needs to run
through the mini scene-graph renderer. But three.js intrinsics inside
`<Canvas>` (`<mesh>`, `<boxGeometry>`, `<meshStandardMaterial>`, …) need
to run through `solid-three-fiber`'s renderer, which constructs three.js
objects.

Without help, all the JSX in a file lands in mini's renderer and the
three.js scene stays empty.

## The fix

This plugin runs **before** `babel-preset-solid`. It walks the AST,
finds every `<Canvas>` element, and rewrites its JSX subtree into a
builder function passed via a `r3fBuild` prop:

```tsx
// Author writes this:
<Canvas style={{ width: 600, height: 400 }}>
  <perspectiveCamera args={[75, 600 / 400, 0.1, 1000]} position={[0, 0, 4]} />
  <ambientLight intensity={0.4} />
  <mesh rotation-y={angle()}>
    <boxGeometry args={[1, 1, 1]} />
    <meshStandardMaterial color={0xff66aa} />
  </mesh>
</Canvas>
```

```jsx
// Plugin rewrites it to (roughly):
<Canvas
  style={{ width: 600, height: 400 }}
  r3fBuild={(h) => [
    h("perspectiveCamera", { args: () => [75, 600 / 400, 0.1, 1000], position: () => [0, 0, 4] }, []),
    h("ambientLight", { intensity: () => 0.4 }, []),
    h("mesh", { "rotation-y": () => angle() }, [
      h("boxGeometry", { args: () => [1, 1, 1] }, []),
      h("meshStandardMaterial", { color: () => 0xff66aa }, []),
    ]),
  ]}
/>
```

`solid-three-fiber`'s `Canvas` reads `r3fBuild` and evaluates it against
its own three-fiber renderer, so the inner tree builds three.js objects.
Outer JSX (`<view>`, `<Canvas>` itself) still goes through mini.

### Reactive props

Each prop value is wrapped in an arrow thunk (`() => expr`). The bridge's
runtime reads the thunk twice:

1. **Eagerly**, once at construction — so the prop value is in place
   before `insertNode` runs (this matters for `args`, which the factory
   reads to construct the underlying three.js class).
2. **Inside `createEffect`** — so signal-driven thunks (`rotation-y={angle()}`)
   re-run when the signal changes and mutate the three.js object in place.

String literals and boolean attributes are passed through unwrapped
(constants don't need reactivity).

### Custom components inside `<Canvas>`

Uppercase JSX tags (`<MyOrbit speed={...} />`) are passed by **identifier**
to the runtime, which calls them with the resolved (non-thunked) props.
The component returns child JSX that the runtime will evaluate via the
same `h` helper.

## Build-pipeline integration

The plugin is registered automatically by `cli/src/build-pipeline.ts`
when the project's `package.json` lists `solid-three-fiber` or
`carbon-three-renderer` as a dependency. Projects that don't depend on
either pay zero cost (the plugin isn't loaded into the Babel chain).

To use it directly with Vite (outside the carbon CLI):

```ts
// vite.config.ts
import { defineConfig } from "vite";
import solid from "vite-plugin-solid";
import { carbonThreeBridge } from "carbon-vite-plugin-three-bridge";

export default defineConfig({
  plugins: [
    carbonThreeBridge(),                                   // BEFORE solid()
    solid({ solid: { generate: "universal", moduleName: "carbon-mini-runtime" } }),
  ],
});
```

## Limitations

- **Spread attributes** (`<mesh {...props} />`) are stashed as
  `__spread<n>` thunks; the runtime evaluates them and applies each
  enumerable key to the underlying three.js object. Order vs. explicit
  attributes follows the order the JSX wrote them in.
- **JSX text content** inside `<Canvas>` (other than whitespace) is
  preserved as a string in the children array but the runtime ignores
  it — three.js has no text concept.
- The plugin can be configured with custom bridge-component names via
  the `bridgeComponents` option (default: `["Canvas"]`):

  ```js
  carbonThreeBridge({ bridgeComponents: ["Canvas", "Scene"] })
  ```

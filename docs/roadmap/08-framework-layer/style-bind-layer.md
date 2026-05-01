# Style bind layer (per-key effect splitting)

This is one of the smaller wins to bring over from the Char spec, but it's the one that makes "fine-grained reactivity" actually fine-grained at the FFI seam. Without it, "Solid is fine-grained" is true at the level of *which signals trigger updates*, but the unit of update on the engine side is the whole `style` object, which means changing one CSS property re-evaluates and re-applies all the others. The fix is small. The win is real.

## What's wrong with whole-object style binding

In a typical Solid-on-DOM setup, `<div style={{ color: theme().accent, padding: theme().pad }}>` compiles to something like `el.setAttribute('style', stringifyStyle(...))` per change. The DOM accepts a stringified style, the browser parses it internally, the browser applies the diff. In practice the browser's CSS parser is fast and the perceived cost is small.

In our setup, style is *not* a string. The bind layer for a `<View>` calls into the engine's `host.setStyle(handle, "color", value)` per key. There is no "stringify the whole object and parse it back" — the engine is happier with one keyed write per property. The question is what the framework does between "the user wrote a style object with reactive values" and "the engine receives one keyed write per change."

The default Solid universal-renderer behavior, which is what `runtimes/mini` does today, is to treat the whole `style` prop as one binding. When any of its inputs change, Solid re-runs one effect that re-computes the whole object and calls some setter. That setter, in our case, has to:

1. Walk every key in the new object.
2. For each key, call `host.setStyle(handle, key, value)`.
3. Walk the previous keys to find any that disappeared, call `host.setStyle(handle, removed_key, undefined)` for each.

The "any input changed → re-do everything" pattern means: if `theme().pad` updates 60 times per second (because `theme` is reactive), every key in the style object's effect re-fires 60 times per second, including the ones that didn't depend on `theme()`. The wasted FFI calls are real — typically 4-8 calls per change instead of 1. For a 100-node UI with reactive themes, that's 400-800 wasted FFI calls per frame. At 1-2 microseconds per FFI call, that's a measurable slice of frame budget.

The win is in tearing the whole-object effect into per-key effects. Each style key gets its own effect. Changing `theme().pad` runs only the `padding` effect; `color`, `flexDirection`, `gap`, etc. don't fire. The FFI call count drops to exactly the number of changed keys — typically 1 per change, sometimes 0 (when the value didn't actually change after equality short-circuiting).

## What `bindStyle` does

The signature, in the layered-on-Solid version:

```ts
function bindStyle(node: NodeHandle, style: StyleObject | (() => StyleObject)): void {
  if (typeof style === "function") {
    // Whole-object reactive: open one effect, diff per render, clear removed keys.
    bindStyleAsObject(node, style);
    return;
  }
  // Plain object: walk keys; per-key reactive.
  for (const key in style) {
    const value = style[key];
    if (typeof value === "function") {
      bindStyleKey(node, key, value);  // opens an effect for this key only
    } else {
      host.setStyle(node, key, value); // inert; one-shot at mount
    }
  }
}

function bindStyleKey(node: NodeHandle, key: string, accessor: () => unknown): void {
  createEffect(() => {
    host.setStyle(node, key, accessor());
  });
}
```

Three cases:

1. **`style={{ color: () => theme().accent }}`** — per-key reactive. The arrow function is the accessor for that key. `bindStyle` opens one effect that reads the accessor and calls `host.setStyle(node, "color", value)`. Changes to `theme()` re-run *only this effect*.

2. **`style={{ padding: 16, color: "red" }}`** — fully inert. No reactive values. `bindStyle` walks the object once at mount and writes each key. No effects at all.

3. **`style={() => themedStyle()}`** — whole-object reactive (the function returns a whole style object). The framework can't statically split this into per-key effects because it doesn't know which keys the function will return. So we open one effect that re-computes the whole object, diffs against the previous, writes changed keys, clears disappeared keys. This is the fall-back path — the same as the default Solid universal-renderer behavior. Users who want per-key splitting use shape (1).

The Babel preset's job is to make shape (1) the default. When the developer writes:

```tsx
<View style={{ color: theme().accent, padding: theme().pad }}>
```

the preset rewrites the reactive expressions as accessors:

```tsx
<View style={{ color: () => theme().accent, padding: () => theme().pad }}>
```

so the bind layer sees per-key arrow functions and can open per-key effects. The user doesn't see this rewriting; from their code's point of view, `theme().accent` is just a value. The Babel transform makes the per-key tracking happen.

## The Babel preset and the seam with Solid's preset

`babel-preset-solid` already does an analogous transform for ordinary props: `<Text x={signal()} />` becomes something like `<Text x={() => signal()} />` so the bind layer can subscribe to the accessor. What it does *not* do — at least not in the universal renderer's default path — is split style-object reactivity per key. Solid sees the style object as one prop; the universal renderer is responsible for whatever per-key handling it wants.

Our work is in the universal renderer's `setProperty` implementation. When the renderer is told "set the `style` property on this node to this value," it dispatches to `bindStyle` (above) instead of doing a single setter call.

Concretely, in `runtimes/mini`:

```ts
const carbonRenderer = createRenderer({
  // ... other host functions ...
  setProperty(node, key, value) {
    if (key === "style") {
      bindStyle(node, value);
      return;
    }
    // ... default per-prop binding ...
    if (typeof value === "function") {
      createEffect(() => host.setProp(node, key, value()));
    } else {
      host.setProp(node, key, value);
    }
  },
});
```

The `setProperty` hook is part of Solid's universal renderer interface. We're not interposing on Solid's internals; we're filling in the renderer's host functions with per-key logic for the `style` key specifically. This is a clean seam.

The Babel preset's job, in the layer-on-Solid story, is to ensure that style values that contain reactive reads are wrapped as arrow functions before the JSX runtime sees them. `babel-preset-solid` already handles this for non-style props; for the style prop it traditionally lets the value pass through as a literal object expression. We add a small visitor pass that walks JSX `style={...}` expressions, finds reactive members in the object literal, and wraps each as an arrow function. The visitor is small — under 100 lines.

The wrapping is conservative: only members that contain a function call where the called value is from a known-reactive source (a signal accessor, a memo) get wrapped. Plain literals stay literal. This avoids over-wrapping (which would create dead effects).

## What this looks like in practice

Before any of this work:

```tsx
const theme = createSignal({ accent: "#7c5cff", pad: 16 });
<View style={{ color: theme().accent, padding: theme().pad, gap: 8 }}>
```

The renderer sees `style={{...}}`. The current implementation either:
- (a) writes the whole object as a single setter call once at mount; subsequent `theme()` updates *don't* propagate because the binding isn't reactive. This is what naive universal renderers do, and it's broken for reactive style. Or:
- (b) wraps the whole object as a `() => styleObject` reactive effect; subsequent updates re-evaluate the whole object and re-apply every key. This is what `babel-preset-solid` produces under the right configuration, but every key fires per change.

After this work:

```tsx
const theme = createSignal({ accent: "#7c5cff", pad: 16 });
<View style={{ color: theme().accent, padding: theme().pad, gap: 8 }}>
//                ^                       ^                    ^
//                preset wraps as          preset wraps as      preset leaves
//                () => theme().accent     () => theme().pad    as literal 8
```

The renderer's `setProperty` for `style` sees an object with two reactive accessors and one literal. It opens an effect for `color` and an effect for `padding`; the `gap` value is written once at mount and never again. When `theme()` updates, both effects re-run (because both depend on `theme`), each producing one FFI call. When some other signal updates that doesn't appear in `theme`, neither effect re-runs.

If the user separately does `setTheme({ accent: "#0bf", pad: 16 })` (only the accent changed), only the color effect re-runs — Solid's per-signal subscriber sets handle that. The padding effect is subscribed to `theme` (because `theme()` is read inside it), so it does re-run, but its body computes `theme().pad` which equals the previous value, the equality check on the engine setter short-circuits, and no FFI call happens. Total cost: one effect re-run that returns early. Zero FFI calls.

Which is exactly what fine-grained reactivity is supposed to deliver.

## How this composes with the layout lane

A subtle point: style writes can affect layout. Setting `padding` or `flexDirection` makes the engine re-run Taffy. Setting `color` or `opacity` doesn't. The framework doesn't need to know which is which — the engine handles dirty-marking internally. But the *lane* an effect runs in matters: a layout-affecting style write should run in the `layout` lane (so Taffy sees it before this frame's layout pass), and a non-layout write can run in `normal` or even `idle`.

`bindStyle` doesn't pick the lane today. The default lane for any effect is `normal`. Users who want a specific style key in a different lane can write it as a separate effect:

```tsx
<View ref={(node) => {
  createEffect(() => host.setStyle(node, "padding", responsivePadding()), { lane: "layout" });
}}>
```

This is verbose but rare. For v1, we don't add lane awareness to `bindStyle`'s key-level effects; everything goes to `normal`. If a real workload demands key-level lane control, v1.1 can add a syntax like `style={{ padding: { value: () => x(), lane: "layout" } }}` — but that's speculative.

## Equality short-circuiting

The bind layer's per-key effect ends with `host.setStyle(node, key, value)`. The engine should equality-check the new value against the previous and skip the actual mutation if they match. This is the engine's job, not the framework's, but worth noting: without equality short-circuiting on the engine side, the per-key effect splitting wins are smaller because we still pay the FFI cost even when the value didn't change.

The engine already does this for some setters (color, padding numbers); the v1 work is to ensure all setters do. That's a `07-renderer/` concern, not framework.

## What about non-style props

The same shape can extend to other compound props. `<View transform={{ x: () => x(), y: () => y() }}>` could have per-key transform effects. `<View border={{ color: ..., width: ... }}>` could have per-key border effects.

For v1, we ship `bindStyle` only. Other compound props are handled as whole-object effects. The shape generalises but the savings are smaller for other props (they're typically 2-4 keys instead of 8-12), and the Babel-preset complexity grows. Wait for evidence that other compound props are a pain point.

## Effort estimate

- **`bindStyle` implementation in the universal renderer.** About 0.5 weeks. The logic is straightforward; the cases are the three described above.
- **Babel preset visitor for per-key style wrapping.** About 1 week. The conservative-wrapping logic needs careful testing — over-wrapping creates dead effects, under-wrapping creates non-reactive style.
- **Tests covering the cases.** About 0.5 weeks. The matrix is small (per-key reactive, fully inert, whole-object reactive, mixed) but each case needs a regression test.
- **Documentation.** About 0.5 weeks. The "your style values become per-key effects automatically" behavior should be documented because it's a subtle thing that affects how authors think about style perf.

Total: 2.5 person-weeks. Low risk; the seam is clean.

## Comparison to other systems

**React's `style`.** React treats the style object as a prop and re-applies the whole object on each render. React doesn't have per-key fine-grained reactivity at all (it has whole-component re-renders), so the question doesn't arise.

**Vue 3.** Vue uses computed reactivity but the style prop traditionally is whole-object. Vue's compiler can hoist static parts but doesn't split per-key reactivity.

**Solid in DOM.** Same as our default — whole-object effects when style is reactive. The DOM's CSS parser smooths over the cost; we don't have that smoothing.

**Char spec.** The Char spec calls out per-key style binding explicitly — see `carbon-ideas/framework/docs/05-rendering.md§"bind layer"` and `carbon-ideas/framework/docs/06-layout.md§"Style props are reactive at key granularity"`. The shape we describe here is exactly the Char shape; we're porting it to the Solid layer.

**Flutter's `style` / `Theme`.** Flutter doesn't have a "style" abstraction in the same shape; styling is via widgets. The closest analog is `BoxDecoration` which is recreated on each rebuild. Different model; not directly comparable.

The pattern: most reactive frameworks have this limitation latent in their style handling. We fix it because we have the leverage — we own both the bind layer and the Babel preset. Doing it makes the framework's "fine-grained" claim true at every level instead of just at the signal level.

## What this enables

- Editing one style key doesn't re-run effects for other keys. The architectural claim of fine-grained reactivity is true at the FFI seam.
- A reactive theme that changes one property only writes that property to the engine, even if many components subscribe.
- Tracy-zone visibility per setter call: with one FFI per actual change, the per-frame paint zones don't have noisy "wasted setter" entries.
- Future per-key lane awareness if we add it (we don't in v1).

## Open sub-questions

1. **Does the Babel-preset wrapping happen *automatically* for any object-literal style, or only when at least one member is reactive?** Today the proposal is "wrap conservatively — only members containing reactive reads." The conservative path means a fully-inert style stays a literal object with no overhead. If we wrapped unconditionally, every style would have arrow-wrapped members and the bind layer would open dead effects. Conservative is right.

2. **What's the inert-style fast path?** If `<View style={{ padding: 16 }}>` has no reactive members, we walk it once at mount and never set up effects. This is implicit in the "function values open effects, plain values write once" rule above. Worth documenting clearly.

3. **What about style merging?** `<View style={[base, override]}>` — array of styles. Today the bind layer doesn't support arrays; users have to merge themselves. We could support it: walk each entry, treat each as its own bind. But it adds preset complexity. Defer until requested.

4. **What about CSS variables, calc(), etc.?** Not on the table. Style values are typed primitives in our model — `padding` is a number, `color` is a string, `opacity` is a number. CSS-string parsing isn't on the kernel's job list.

5. **Does `bindStyle` integrate with theme contexts?** Yes naturally — theme values come from a Solid context, accessed via `useContext`, and any access inside an arrow-wrapped style member becomes a tracked read. No special integration needed.

These are details that resolve as `bindStyle` ships; none affect the design.

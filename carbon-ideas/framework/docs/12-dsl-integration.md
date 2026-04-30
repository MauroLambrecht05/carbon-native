# DSL Integration

The Carbon DSL ([`../DSL`](../../DSL)) lowers high-level constructs into
runtime calls. Each construct has an exact lowered shape; the
framework provides exactly the API needed for that shape.

## What the DSL emits

| DSL | Lowered call | Char export |
|---|---|---|
| `native fn x = a.b` | `const x = (...) => __invokeTyped("a::b", ...)` | (DSL runtime — not Char) |
| `native signal x = p::e` | `const x = nativeSignal("p::e", initial, opts)` | `nativeSignal` |
| `draw F() { … }` | `const F = (props) => __drawList((b) => ops)` then `<F .../>` mounts a `<Draw ops={list}>` | `<Draw>` element |
| `on a.b (e) { … }` | `effect(() => { listen("a::b", (e) => { … }); })` (with cleanup) | `effect`, `getHost().listen` |
| `@needs(...)` | strips at compile time | (compile-time only) |
| `using x = e` | TC39 explicit-resource-management; cleanups call `Symbol.dispose` | (language built-in) |
| `worker fn f() { … }` | `__workerProxy("module#f")` | (DSL runtime) |
| `asset("./x.png")` | `__asset("hash...")` | (DSL runtime) |

The Char-flavoured items map to:

- `nativeSignal` — `@carbon/char/reactivity/native-signal`.
- `effect`, `signal`, `derive` — `@carbon/char/reactivity/signal`.
- `<Draw ops={...}>` — JSX intrinsic, mounted as a `DrawNode`.
- `getHost().listen` — host channel subscription.

The DSL's own runtime (`@carbon/dsl-runtime` — `__invokeTyped`,
`__drawList`, etc.) is a peer of Char. They don't import from each
other. The DSL chooses between Solid and Char by configuration
(`runtime: "char"`), which only flips which framework's
`onCleanup`/`createSignal`/etc. it lowers names against.

## Pass order

```
source.tsx
  ↓ DSL preprocessor (textual; rewrites `draw F`, `on a.b`, etc.)
  ↓ @babel/preset-typescript
  ↓ @carbon/dsl-babel  (configured with runtime: "char")
  ↓ @babel/plugin-proposal-decorators (legacy: false, version: 2023-05)
  ↓ @babel/plugin-proposal-explicit-resource-management
  ↓ babel-preset-char  (wrap reactive props, then JSX → jsx())
  ↓ @babel/preset-env
  → out.js + sourcemap
```

Why this order:

- DSL runs after preset-typescript so types are gone.
- DSL runs **before** char-preset because:
  - The `draw` JSX-rejection diagnostic needs to see literal JSX.
  - Lowered DSL calls produce ordinary code that char-preset's
    reactive-prop wrapping can then handle uniformly.
- char-preset runs **before** preset-env so JSX is still XML when our
  visitor reaches it.

## What Char must provide for the DSL

The DSL targets a fixed export shape from Char. That shape is part of
the DSL/Char compatibility contract; see
[`14-versioning.md`](./14-versioning.md).

The required exports:

```ts
export function nativeSignal<T>(
  channel: string,
  initial: T,
  opts?: { coalesce?: ... }
): Signal<T>;

export function signal<T>(initial: T, opts?: ...): Signal<T>;
export function derive<T>(fn: () => T, opts?: ...): Derived<T>;
export function effect(fn: () => void | (() => void), opts?: ...): { dispose(): void };
export function onCleanup(fn: () => void): void;
export function untrack<T>(fn: () => T): T;
export function batch<T>(fn: () => T): T;
```

Plus the JSX runtime entry. Removing any of these is a breaking change
for the DSL.

## Flagging breaking changes

Char's package.json lists a `dslCompatVersion` field (planned). The
DSL's babel plugin reads that field at install time (or via a small
node script at build start) and warns if it doesn't match the DSL's
expected version. See [`14-versioning.md`](./14-versioning.md).

## Examples

### `native signal`

```tsx
native signal cpu = sysinfo::cpu_usage;
```

Lowers to:

```ts
const cpu = nativeSignal("sysinfo::cpu_usage", 0, { coalesce: "latest" });
```

Reading `cpu()` inside a derive subscribes; the signal updates at most
once per frame regardless of plugin emit rate.

### `draw`

```tsx
draw Bar({ value }: { value: () => number }) {
  rect(0, 0, 200, 8, fill: "#1a1a1f");
  rect(0, 0, value() * 10, 8, fill: "#7c5cff");
}

<View><Bar value={count} /></View>
```

Lowers (sketch):

```ts
const Bar = (props: { value: () => number }) => __drawList((b) => {
  b.rect(0, 0, 200, 8, { fill: "#1a1a1f" });
  b.rect(0, 0, props.value() * 10, 8, { fill: "#7c5cff" });
});

jsx(View, { children: jsx(Bar, { value: count }) });
```

`Bar` returns a `DrawList`. The JSX runtime wraps it in a `<Draw>`
element so the renderer mounts it as a `DrawNode`. The framework then
opens an effect that re-evaluates the `__drawList` builder when
`count()` changes — same machinery as any other reactive prop.

### `on`

```tsx
function FileWatcher() {
  on fs.changed(path) {
    console.log("changed", path);
  }
}
```

Lowers to:

```ts
function FileWatcher() {
  effect(() => {
    const sub = getHost().listen("fs::changed", (path) => {
      console.log("changed", path);
    });
    return () => sub.unsubscribe();
  });
}
```

The cleanup hook (returned from the body) ensures the subscription
goes away when the component unmounts.

### `using`

```tsx
function Open(props: { id: string }) {
  effect(async () => {
    using fh = await fs.open({ id: props.id });
    setText(await fh.readAll());
  });
}
```

`using` is a TC39 feature; `fh.dispose()` runs at scope exit. Combined
with effect re-execution on `props.id` change, the resource closes on
each re-run.

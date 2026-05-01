# DSL Syntax Reference

Every construct below is **shape-recognised** by the Babel plugin. The
TypeScript parser sees ordinary syntax — labelled statements,
decorators, calls, `using` declarations — and the plugin matches the
specific shape produced by each construct.

This file is the canonical reference. The deeper *why* — alternatives
considered for each shape, rejection criteria — lives in
`02-compilation.md`.

---

## 1. `native fn` — typed plugin call

### Shape

```tsx
native fn <id> = <plugin-name>.<command>;
```

### Example

```tsx
native fn ping = my-plugin.ping;
native fn echo = my-plugin.echo;

const reply = await echo({ message: "hi" });
//    ^? { greeting: string; message: string; length: number }
```

### Lowered output

```ts
import { __invokeTyped } from "@carbon/dsl-runtime";
import type { Commands } from "@carbon/types/plugins/my-plugin";

const ping = __invokeTyped<Commands["ping"]["args"], Commands["ping"]["reply"]>(
  "my-plugin::ping",
);
const echo = __invokeTyped<Commands["echo"]["args"], Commands["echo"]["reply"]>(
  "my-plugin::echo",
);
```

### Notes

- The right-hand side is `<plugin-name>.<command>`. Both halves are
  validated against the loaded plugin manifest cache.
- The plugin name segment may contain `-` because we accept it as a
  TypeScript identifier-or-MemberExpression-of-Identifiers and rebuild
  the `kebab` name from the original source span (see `02-compilation.md`
  §plugin-name handling).
- The implied permission `plugin:<name>` is added to the module's
  `@needs` set automatically.
- The argument and return types come from generated
  `@carbon/types/plugins/<name>.d.ts` (see `03-type-generation.md`).

### Diagnostics

| Condition | Message |
|---|---|
| Plugin not in `carbon.config.ts` | `unknown plugin '<name>' — declared plugins: a, b, c` |
| Command not in plugin manifest | `plugin '<name>' has no command '<cmd>' (did you mean 'pingg'?)` |
| RHS shape doesn't match | `expected 'plugin.command', got '<source>'` |

---

## 2. `native signal` — reactive bridge

### Shape

```tsx
native signal <id> = <plugin-name>::<event>;
```

The `::` (rather than `.`) is deliberate: it mirrors how the runtime
addresses event channels and visually separates command-style names
from signal-style names.

### Example

```tsx
native signal cpu     = sysinfo::cpu_usage;   // number
native signal memUsed = sysinfo::memory_used; // bigint
```

### Lowered output

```ts
import { nativeSignal } from "@carbon/runtime";

const cpu     = nativeSignal<number>("sysinfo::cpu_usage", 0);
const memUsed = nativeSignal<bigint>("sysinfo::memory_used", 0n);
```

`nativeSignal` already wires `listen` + initial-value handling +
`onCleanup` itself; the DSL just supplies the channel id, the payload
type, and a sentinel default.

### Default-value selection

The DSL synthesises the initial value from the inferred payload type:

| TypeScript type | Initial |
|---|---|
| `number` | `0` |
| `bigint` | `0n` |
| `string` | `""` |
| `boolean` | `false` |
| array `T[]` | `[]` |
| record / interface | `null` (typed as `T \| null`) |
| union with `null` already | `null` |

If the user wants a different initial they fall back to manual
`nativeSignal(...)`. Forcing them to write `native signal x: number =
sysinfo::cpu_usage = 50` would clutter the syntax.

---

## 3. `draw` blocks — direct Skia primitives

### Shape

```tsx
draw <Name>(<params>) { <body> }
```

### Example

```tsx
draw Sparkline({
  data, w, h, stroke = "#7c5cff",
}: { data: number[]; w: number; h: number; stroke?: string }) {
  rect(0, 0, w, h, fill: "#1a1a1f");
  if (data.length < 2) return;

  const max = Math.max(...data);
  path((p) => {
    for (const [i, v] of data.entries()) {
      const x = (i / (data.length - 1)) * w;
      const y = h - (v / max) * h;
      i === 0 ? p.moveTo(x, y) : p.lineTo(x, y);
    }
  }, { stroke, strokeWidth: 1.5 });
}
```

### Vocabulary

The body recognises:

```
rect / circle / oval / line / arc / path / text / image
clip / unclip / transform / push / pop
```

Plus calls to other identifiers that resolve to user-declared `draw`
blocks (composition).

### Reserved-vs-user identifiers

The visitor maintains a fixed `RESERVED` set. A call `foo(...)` inside
a `draw` body is rewritten to `$.foo(...)` if and only if:

1. `foo` is in `RESERVED`, **and**
2. `foo` does not resolve to a binding in any *enclosing* scope (a user
   shadowing the reserved name keeps their own `foo`).

A call to an identifier that resolves to another `draw`-bound name is
rewritten to `$.subdraw(<Name>, <args>)` so that the runtime can inline
the child op-list under the same paint pass.

### Painting opts as named-argument pseudo-syntax

`rect(0, 0, w, h, fill: "#1a1a1f")` looks like a named argument but is
parsed as a labelled statement inside an argument list — which TS
**doesn't** accept. We therefore canonicalise to:

```tsx
rect(0, 0, w, h, { fill: "#1a1a1f" })
```

i.e. the trailing arg is an object literal. The `fill: "..."` shorthand
shown in earlier docs was illustrative; the implementation requires the
trailing object literal. Reason: keep the parser unmodified.

### Lowered output

```ts
import { __drawList } from "@carbon/dsl-runtime";

function Sparkline(props: { data: number[]; w: number; h: number; stroke?: string }) {
  const { data, w, h, stroke = "#7c5cff" } = props;
  return __drawList(($) => {
    $.rect(0, 0, w, h, { fill: "#1a1a1f" });
    if (data.length < 2) return;
    const max = Math.max(...data);
    $.path((p) => { /* ... */ }, { stroke, strokeWidth: 1.5 });
  });
}
```

### Banned constructs

- JSX inside the body — `path(...)` is intentionally not a JSX element.
- `await` inside the body — paint passes must complete in one frame.
- Reads of Solid signals (`accessor()` calls flagged via the framework
  registry) — the DSL refuses, because read-during-paint defeats
  scheduling. Move the read into props.

---

## 4. `on` blocks — event handlers

### Shape

```tsx
on <plugin-name>.<event> (<param>) { <body> }
```

### Example

```tsx
on my-plugin.ready (p) {
  console.log("plugin loaded", p.version);
}
```

### Lowered output

```ts
import { listen } from "@carbon/runtime";
import { onCleanup } from "solid-js";

onCleanup(listen("my-plugin::ready", (p) => {
  console.log("plugin loaded", p.version);
}));
```

When `on` blocks appear at module top level (not inside a component
function) they are converted to `listen("...", ...)` without `onCleanup`
— the listener lives for the life of the module. The DSL rejects `on`
blocks at module top level if any free identifier in the body refers to
a binding that needs lifecycle scoping (e.g. component-local signal).

---

## 5. `@needs` — permission manifest

### Shape

```tsx
@needs(<perm>, <perm>, ...)
```

### Example

```tsx
@needs("fs:read:./assets", "net:https://api.example.com")
export function App() { ... }
```

### Behaviour

- `@needs(...)` is stripped from the AST.
- Each string argument is normalised (`net:https://x/` → `net:https://x`)
  and added to the per-build permission set.
- The build emits `dist/.permissions.json` for the CLI to merge into
  `carbon.config.ts`.
- Plugins referenced by `native fn` / `native signal` / `on` contribute
  `plugin:<name>` automatically; their declared `[permissions]` table
  contributes the rest. See `04-permissions.md` for the full algorithm.

### Validation

The permission grammar is:

```
perm        ::= category ":" scope (":" args)?
category    ::= "fs" | "net" | "shell" | "clipboard"
              | "notifications" | "plugin" | <custom>
scope       ::= "read" | "write" | "exec" | "*" | <plugin-name> | <url>
args        ::= <path> | <url-pattern>
```

Misformatted permissions fail the build with a code-frame error.

---

## 6. `using` — native resource handles

### Shape

```tsx
using <id> = <expr>;
```

### Behaviour

This is **TC39 explicit resource management**, already supported by
Babel's `@babel/plugin-proposal-explicit-resource-management`. The DSL
does not transform `using` itself; it simply requires the host's
native-handle types to implement `[Symbol.dispose]`.

### Example

```tsx
async function readLog() {
  using fh = await fs.open("/var/log/app.log");
  return await fh.readAll();
}
```

The DSL plugin's only contribution: when typing a `using` binding whose
RHS is a `native fn` call, it inserts the right `Symbol.dispose`
declaration into the generated `.d.ts`.

---

## 7. `worker fn` — engine-thread functions

### Shape

```tsx
worker fn <name>(<params>) { <body> }
```

### Example

```tsx
worker fn render(samples: Float32Array): Float32Array {
  return fft(samples);
}

const spectrum = await render(buffer);
```

### Closure-capture rules

The body may freely reference:

- module-level `const` bindings whose initialiser is a literal,
  arithmetic on literals, a call to another `worker fn`, or an `import`
  binding from a module flagged `"sideEffects": false`;
- the function's own parameters and locals;
- any `worker fn` declared in the same module.

The body may **not** reference:

- Solid / Char signals (`accessor()` calls);
- DOM-side or component-side bindings (`mount`, `useContext`, JSX);
- `let` / `var` bindings from enclosing function scope;
- imports from a module that itself imports `solid-js` or `@carbon/runtime`'s
  UI surface.

A free-variable scan walks the body's identifier references, resolves
each through Babel's scope chain, and rejects any binding that fails
the rules. See `07-worker-boundary.md` for the exact algorithm and the
list of safelisted modules.

### Lowered output

The plugin splits the module into two emitted files:

1. The original file (`Foo.tsx`) keeps a UI-side proxy:

   ```ts
   import { __workerProxy } from "@carbon/dsl-runtime";
   const render = __workerProxy<[Float32Array], Float32Array>("Foo#render");
   ```

2. A side file `Foo.workers.ts` contains the registration:

   ```ts
   import { registerWorker } from "@carbon/dsl-runtime";
   registerWorker("Foo#render", function render(samples: Float32Array) {
     return fft(samples);
   });
   ```

The bundler uses a separate entry for `*.workers.ts` files so the
engine thread loads only those.

---

## 8. `asset()` — bundled resources

### Shape

```tsx
asset(<string-literal-path>)
```

### Example

```tsx
const logo = asset("./logo.png");
<Image src={logo} />
```

### Behaviour

- The path is resolved relative to the source file.
- The file is read, hashed (BLAKE3-128, hex-truncated to 16 chars), and
  recorded in `dist/.assets.json` mapping `hash → { path, mime, size }`.
- The call is rewritten to `__asset("<hash>")`.
- At runtime `__asset` returns an opaque `AssetHandle` that the engine
  resolves against the bundle.

See `06-asset-pipeline.md` for the full pipeline and bundle layout.

---

## Composition

The constructs compose freely with normal Solid / Char:

```tsx
@needs("plugin:my-plugin", "fs:read:./logs")
import { createSignal } from "solid-js";

native fn echo      = my-plugin.echo;
native fn openLog   = fs.open;
native signal ready = my-plugin::ready;

export function Greeter(props: { name: string }) {
  const [reply, setReply] = createSignal("");

  on my-plugin.ready (p) {
    console.log("plugin v", p.version);
  }

  return (
    <View>
      <Text>{ready() ? `ok` : `…`}</Text>
      <Button onPress={async () => {
        using fh = await openLog({ path: "./logs/x", mode: "r" });
        const r = await echo({ message: await fh.readAll() });
        setReply(r.greeting);
      }}>go</Button>
    </View>
  );
}
```

# Compilation

This file describes how the Babel plugin recognises each construct,
the order in which passes run, how the plugin coordinates with sibling
presets, and the mechanics of source-map preservation and multi-file
aggregation.

## AST recognition strategy

The plugin does **not** modify `@babel/parser`. Every construct is
recognised by *shape-matching* AST nodes that the parser already
accepts. The mapping:

| Construct | Parsed as | Recognised by |
|---|---|---|
| `native fn x = a.b` | `LabeledStatement { label: "native", body: ExpressionStatement { ... } }` | label name + RHS shape |
| `native signal x = a::b` | `LabeledStatement { label: "native", body: LabeledStatement { label: "signal", ... } }` | nested labels + RHS shape |
| `draw F() { ... }` | `LabeledStatement { label: "draw", body: FunctionDeclaration }` (after we permit the parser to read `F` as the function name via a small workaround — see below) | label + function-decl shape |
| `on a.b (x) { ... }` | `LabeledStatement { label: "on", body: ExpressionStatement { CallExpression with arrow body } }` — see below | label + call-expression shape |
| `@needs(...)` | `Decorator { expression: CallExpression { callee: Identifier("needs") } }` | decorator name |
| `using x = e` | TC39 `VariableDeclaration { kind: "using" }` | native Babel support |
| `worker fn f() { ... }` | `LabeledStatement { label: "worker", body: LabeledStatement { label: "fn", body: FunctionDeclaration } }` | nested labels + fn shape |
| `asset("./x.png")` | `CallExpression { callee: Identifier("asset"), args: [StringLiteral] }` | callee name + arg type |

### Subtleties

#### The `native signal x = a::b` case

`a::b` is **not** valid TypeScript; the `::` operator is a TC39 stage-1
proposal that Babel can parse via `@babel/plugin-proposal-pipeline-operator`
and friends but is generally off in production. Two options:

1. **Require `--proposal-bind` parser plugin.** Pulls in a stalled
   proposal for the parser. We rejected this — the Carbon CLI shouldn't
   force users into an experimental parser flag.
2. **Use `.` and disambiguate by context.** A `LabeledStatement {
   label: "signal" }` whose RHS is `a.b` is interpreted as a signal
   binding regardless of whether the user wrote `::` or `.`. The DSL
   plugin pre-parses the original source slice for the RHS to detect
   `::`, and for ergonomics accepts both spellings.

We chose option 2. The lowered runtime call always uses `::` in the
channel string — i.e. the wire format is invariant, and the source can
be either spelling.

#### The `draw F(...) { ... }` case

A labelled statement whose body is a `FunctionDeclaration` parses fine
when the function is named:

```tsx
draw: function F(...) { ... }
```

But `draw F(...) { ... }` (no leading colon, no `function` keyword)
does **not** parse as a labelled statement because TS expects a colon
after the label. We had three choices:

1. Require users to write `draw: function F() { ... }` — ugly.
2. Add a small Babel `parserOverride` that synthesises the colon — too
   invasive.
3. Accept `draw F(...) { ... }` only when written *exactly* as `draw F`
   inside a TypeScript-aware preprocessor pass that prepends the colon
   and `function`.

We chose **option 3**. The DSL plugin ships a tiny **preprocessor**
that runs inside Babel's `parserOverride` hook. It rewrites textually,
not via AST, using a regex that's specific enough to be safe:

```
^\s* (native|draw|on|worker)\s+ (fn\s+)?([A-Za-z$_][A-Za-z0-9$_-]*) (\s*\(|\s*=)
```

The matched line is rewritten into a labelled-statement-friendly form
*before* the parser runs:

| Source | Rewritten to |
|---|---|
| `draw F(p) { … }` | `draw: function F(p) { … }` |
| `native fn x = a.b` | `native: { fn: x = a.b }` (block-statement label nest) |
| `native signal x = a.b` | `native: { signal: x = a.b }` |
| `on a.b (p) { … }` | `on: __on_a__b((p) => { … })` (synthetic call) |
| `worker fn f() { … }` | `worker: { fn: function f() { … } }` |

The visitors then read the rewritten form. The rewriter preserves byte
offsets by inserting padding so that source-map `original.column`
values stay valid (we insert exactly as many extra characters as we
consume from whitespace; if there's no whitespace to consume we
fall back to comment padding `/**/`).

This is the only piece of textual munging in the pipeline. Everything
else is AST-level. The reason we do it this way: it's the smallest
possible change to keep the parser standard. Other paths (custom
parser fork, prettier plugin, `babel-plugin-syntax-foo`) are all
heavier.

#### The `on a.b (p) { ... }` case

Same colon-after-label problem. The preprocessor rewrites to
`on: __on_a__b((p) => { … })`. The visitor then matches the synthetic
`__on_<plugin>__<event>` callee.

The synthetic name is chosen so an accidental collision with a
user-written identifier is essentially impossible (`__on_` prefix +
double-underscore segments).

### What the preprocessor does NOT do

- It does **not** introduce new keywords. After rewriting, every
  construct is still ordinary TS.
- It does **not** inspect TypeScript types. The TS parser still runs
  unchanged after rewriting.
- It does **not** move code across line boundaries. Source maps remain
  trivially line-aligned.

## Pass order

```
source.tsx
  ↓ DSL preprocessor       (textual; one regex, ~100 LOC)
  ↓ @babel/preset-typescript
  ↓ @carbon/dsl-babel       (this plugin — operates on AST)
  ↓ @babel/plugin-proposal-decorators (legacy: false, version: 2023-05)
  ↓ @babel/plugin-proposal-explicit-resource-management
  ↓ babel-preset-solid     (or babel-preset-char)
  ↓ @babel/preset-env
  → out.js + sourcemap
```

`@carbon/dsl-babel` runs **after** TypeScript stripping (so we don't
have to think about `as` casts and type annotations on labels) and
**before** Solid's JSX transform (so we still see literal JSX inside
`draw` blocks for the JSX-rejection diagnostic).

The decorators plugin is configured with `legacy: false` so that
`@needs(...)` compiles via the modern path. The DSL strips `@needs`
before the decorators plugin sees it; everything else flows through.

## Multi-file aggregation

A single Babel run sees one file at a time. Aggregation across files
requires a per-build singleton.

The plugin's `pre` hook calls `BuildContext.acquire(opts)`, which
returns a singleton keyed by the canonicalised path of
`carbon.config.ts`. Each visitor pushes into that context:

- `permissions`: `Set<string>` — every `@needs` arg + every implied
  permission from referenced plugins.
- `assets`: `Map<hash, AssetEntry>` — every `asset(...)` call site,
  deduped by content hash.
- `workers`: `Map<id, WorkerSpec>` — every `worker fn` declaration,
  keyed by `<module-id>#<fn-name>`.
- `nativeRefs`: `Map<plugin, Set<command|event>>` — for diagnostics
  ("plugin X is declared but never used").

The `post` hook on the **last file processed** flushes the context to
disk:

- `dist/.permissions.json`
- `dist/.assets.json`
- `dist/.workers.json`

How does the plugin know which file is last? It doesn't — Babel doesn't
tell. Instead, the CLI writes the manifests after `babel build`
returns. The plugin's `post` hook only updates the in-memory context;
the CLI calls `BuildContext.flush()` once compilation is done.

For incremental dev (`carbon dev`), the CLI calls `BuildContext.invalidate(path)`
when it sees a file change, which removes that file's contributions
from the context before re-running the plugin on the changed file.

## Source-map handling

Two challenges:

1. **The preprocessor adds characters.** Since it pads to preserve
   column offsets, the `lines` axis is preserved exactly and column
   offsets within rewritten lines are within ±1 char of original. We
   accept a 1-char drift on `draw F` lines as the cost of the design.

2. **Visitor replacements may lose location data.** Every `path.replaceWith`
   in our visitors is preceded by `t.inheritsComments` and uses
   `path.replaceWith(t.cloneNode(repl))` with `repl.loc = path.node.loc`
   manually copied. The helper `copyLoc(src, dst)` in `source-map.ts`
   does this consistently.

For new nodes that don't correspond to any source span (e.g. the
auto-injected `import { __invokeTyped }` declaration), we deliberately
leave `loc` undefined so the source-map generator doesn't emit
misleading mappings.

## Interaction with `babel-preset-solid`

Solid's preset rewrites JSX into `createComponent` and template
nodes. The DSL must run before this for two reasons:

1. The `draw`-block JSX-rejection diagnostic needs to see literal JSX
   in the body.
2. `on` blocks hoist `onCleanup(...)` calls into the enclosing
   component function — easier to detect that scope when components are
   still plain functions returning JSX rather than `createComponent`.

The DSL emits standard ESM imports for everything; Solid's preset is
not aware of `@carbon/dsl-runtime` and treats it as any other module.

## Interaction with `babel-preset-char`

`Char` is the alternative reactive layer in `framework/`. Its preset
replaces Solid's, but the public surface (`createSignal`, `onCleanup`,
JSX semantics) is similar enough that the DSL needs only a config
switch:

```js
{ runtime: "solid" | "char" }
```

That switch flips the import target for `nativeSignal`, `listen`,
`onCleanup`, and the `__drawList` runtime entry point. See
`10-framework-integration.md`.

## What the plugin does NOT do

- It does not run at runtime.
- It does not replace the type checker. `tsc` validates the lowered
  code against the generated `.d.ts` files.
- It does not modify or delete source files. All output is via Babel's
  emit pipeline; manifests are written by the CLI.
- It does not perform escape analysis on async code (we accept that
  worker-fn closure rules can be conservative).

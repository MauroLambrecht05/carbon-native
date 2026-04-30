# Carbon DSL Overlay

A Babel-plugin overlay on top of TypeScript / TSX that gives Carbon apps
eight syntactic constructs for talking to the native engine, plugins,
the worker pool, the asset pipeline, and the permission system.

The DSL is **not a separate language**. Files stay `.tsx`, the standard
TypeScript parser reads them, IDEs keep their tooling. We piggy-back on
existing accepted-by-the-grammar shapes (labelled statements,
decorators, `using`, tagged calls) and rewrite them in a Babel pass that
runs immediately before `babel-preset-solid` (or `babel-preset-char`,
when the app uses Char).

## Why an overlay rather than a real DSL?

We considered four alternatives before committing to the labelled-
statement approach:

1. **Custom parser fork.** Maximum syntactic freedom, but loses every
   piece of TS tooling: language server, refactors, prettier, eslint,
   incremental builds. Cost too high for the marginal expressiveness.
2. **Tagged template literals** (e.g. `` native`fn ping = my-plugin.ping`
   ``). Parser-friendly but the result reads worse than a labelled
   statement, hides identifiers from go-to-definition, and forces the
   plugin to re-parse a string we already had.
3. **JSX directives** (`<native-fn name="ping" />`). Composable in
   theory; in practice the directive bodies want to be statements, not
   children. Forcing imperative code into JSX is syntactic blackmail.
4. **Type-level encoding**. Cute (`const ping: Native<"my-plugin.ping">`)
   but generates no runtime code and can't run a permission collector.

The labelled-statement approach loses some readability vs. a real
keyword (`native fn` vs. `native: fn = ...`), but every other property
is preserved. We pay for it with a small post-parse pattern matcher.

See `docs/02-compilation.md` §AST recognition for the full alternatives
matrix.

## What the DSL adds

| Construct | Compiles to | Buys you |
|---|---|---|
| `native fn ping = my-plugin.ping` | typed `__invokeTyped()` wrapper | command + arg/return type-check against `plugin.toml` |
| `native signal cpu = sysinfo::cpu` | `nativeSignal` w/ auto cleanup | reactive bridge, no manual subscription |
| `draw F({...}) { rect(...) }` | flat Skia op-list builder | direct GPU primitives, batched paint pass |
| `on plugin.ready (p) { ... }` | scoped `listen` handler | event-name checked at compile time |
| `@needs("fs:read:assets")` | manifest entry collected at build | permissions auto-merged into `carbon.config.ts` |
| `using fh = plugin.openFile(p)` | TC39 explicit-resource lowering | no leaked native handles |
| `worker fn heavy() { ... }` | engine-thread function + UI proxy | clear thread boundary; UI thread stays responsive |
| `asset("./logo.png")` | resolved + bundled at build | missing-asset = compile error |

## Folder layout

```
DSL/
├─ README.md
├─ docs/
│  ├─ 01-syntax.md
│  ├─ 02-compilation.md
│  ├─ 03-type-generation.md
│  ├─ 04-permissions.md
│  ├─ 05-diagnostics.md
│  ├─ 06-asset-pipeline.md
│  ├─ 07-worker-boundary.md
│  ├─ 08-draw-blocks.md
│  ├─ 09-versioning.md
│  └─ 10-framework-integration.md
├─ examples/                          one .tsx file per construct + edge cases
├─ babel-plugin/
│  ├─ src/
│  │  ├─ index.ts                     plugin entry, visitor wiring
│  │  ├─ context.ts                   per-build BuildContext
│  │  ├─ manifest.ts                  plugin.toml loader + cache
│  │  ├─ imports.ts                   on-demand import injection
│  │  ├─ identifiers.ts               reserved-vs-user identifier resolution
│  │  ├─ validate.ts                  diagnostic helpers + suggestion engine
│  │  ├─ scope-analysis.ts            free-variable analysis for worker fn
│  │  ├─ asset-graph.ts               file resolution + content hashing
│  │  ├─ permission-set.ts            permission collector + normaliser
│  │  ├─ worker-registry.ts           split-module emitter
│  │  ├─ source-map.ts                location preservation helpers
│  │  └─ visitors/
│  │     ├─ native-fn.ts
│  │     ├─ native-signal.ts
│  │     ├─ draw-block.ts
│  │     ├─ on-block.ts
│  │     ├─ needs-decorator.ts
│  │     ├─ worker-fn.ts
│  │     └─ asset-call.ts
│  ├─ __fixtures__/                   input.tsx → expected.js per visitor
│  └─ __tests__/                      test runner + diagnostic snapshots
└─ runtime/
   └─ src/
      ├─ index.ts                     re-exports
      ├─ invoke.ts                    typed FFI wrapper
      ├─ draw.ts                      DrawList / op-encoding / batching
      ├─ asset.ts                     hash → handle resolution
      ├─ worker.ts                    UI-side proxy + registration
      ├─ events.ts                    on-block listen wrapper
      ├─ permissions.ts               runtime permission shims
      └─ devtools.ts                  tracing wrappers
```

## Status

Spec, architecture and reference implementation. The plugin is written
against `@babel/core` 7.x; the algorithms in each visitor are real, not
placeholders. The runtime helpers define the wire formats (op-list,
worker IPC envelope, asset-handle layout) and stub out the engine
bindings — those land in `framework/` and are imported as
`@carbon/runtime`.

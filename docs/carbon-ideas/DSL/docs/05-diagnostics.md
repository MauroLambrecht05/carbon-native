# Diagnostics

Compiler errors are user-experience. Bad ones make a tool feel broken;
good ones make it feel friendly. The DSL plugin treats every visitor's
error path as a feature, not an afterthought.

## Error model

All diagnostics are produced via `validate.ts`'s `report(path, code, ctx)`,
which:

1. Resolves the right `Path` (preferring the inner-most node that
   carries the offending source span — e.g. for an unknown plugin
   command, the diagnostic points at the `cmd` Identifier, not the
   whole `LabeledStatement`).
2. Looks up the message template by code.
3. Optionally runs a *suggester* to add `did you mean ...?` hints.
4. Calls Babel's `path.buildCodeFrameError(message)` so the resulting
   exception carries a code-frame.

A diagnostic looks like:

```
src/App.tsx:14:21
  12 |
  13 | // Read CPU samples from the sysinfo plugin.
> 14 | native signal cpu = sysinfo::cpu_uasge;
     |                              ^^^^^^^^
  15 |
  16 | export function Stats() {
  17 |   return <Text>{cpu()}</Text>;

  carbon-dsl: plugin 'sysinfo' has no event 'cpu_uasge'.
  Did you mean 'cpu_usage'?
  Known events: cpu_usage, memory_used, ready.
```

## Codes

Every diagnostic carries a stable code so users (and CI) can match on
it. Codes are 4-letter prefixes per category:

```
NFN001 native fn — unknown plugin
NFN002 native fn — unknown command
NFN003 native fn — invalid RHS shape
NSG001 native signal — unknown event
NSG002 native signal — non-inferrable type
DRW001 draw block — JSX inside body
DRW002 draw block — await inside body
DRW003 draw block — Solid signal read inside body
DRW004 draw block — unknown op identifier
ONB001 on block — unknown plugin
ONB002 on block — unknown event
WRK001 worker fn — captured UI binding
WRK002 worker fn — JSX in body
WRK003 worker fn — async closure not analysable
NDS001 needs — invalid permission grammar
NDS002 needs — unknown category
NDS003 needs — non-literal argument
AST001 asset — file not found
AST002 asset — file outside project root
AST003 asset — unsupported MIME type
PRE001 preprocessor — ambiguous label rewrite
```

## Suggestion engine

Two strategies, used independently:

### Levenshtein-1 over a fixed candidate set

Used for: command names, event names, draw-op names, permission
categories.

`suggest(input, candidates)` returns the candidate with edit distance ≤
2 (or ≤ floor(input.length / 4), whichever is larger). Returns `null`
if no candidate is within range.

### Substring expansion

Used for: plugin names. If `sysinf` is unknown but `sysinfo` is
declared, suggest `sysinfo`. We use this in addition to Levenshtein
because long plugin names with shared prefixes (e.g.
`sap-cdc-client`, `sap-cdc-server`) often suffer prefix-only typos.

## Cross-file references

When a `native fn` references a plugin command whose declaration the
user changed in `plugin.toml`, we want the error to point at the call
site **and** the manifest:

```
src/App.tsx:14:21  carbon-dsl: command 'echoo' not found in plugin 'my-plugin'.
  > 14 | native fn echo = my-plugin.echoo;
                                   ^^^^^

plugins/my-plugin/plugin.toml:31:1
  [commands]
  ping = { ... }
  echo = { ... }   <-- did you mean this one?
```

We can't trivially do this through Babel's code-frame helper (it knows
only the current file). The `validate.ts` module returns a
`MultiFrameError` whose `.frames` array contains additional
`{ filename, loc, gutter }` entries; the CLI's diagnostic printer
renders all of them.

## Diagnostic test layout

`__fixtures__/diagnostics/<code>/<case>/`:

```
__fixtures__/diagnostics/NFN002/typo/
  ├─ input.tsx
  └─ expected.txt        ← snapshot of the rendered diagnostic
```

The runner in `__tests__/diagnostics.test.ts` runs each input through
the plugin and asserts the printed diagnostic matches `expected.txt`.
Snapshots are updated with `pnpm test -u`.

## Severity

The plugin emits three severities:

- **error** — fails the build.
- **warn** — printed but doesn't fail.
- **note** — only shown with `--verbose` or when attached to another
  diagnostic as supporting context.

In `carbon dev` mode, all severities are logged to the devtools panel
in real time; only `error` interrupts the dev server's reload.

## What we deliberately do NOT do

- Auto-fix on save. Too easy for the fixer to corrupt user code on a
  subtle mismatch. The CLI offers `carbon dsl fix` as an opt-in batch
  command instead.
- Multi-error recovery. Babel doesn't make that ergonomic; we report
  the first error per visitor and move on. Users iterate.
- Custom error formatting. We use Babel's standard code-frame so
  third-party tooling (eslint reporters, IDE error overlays) can
  consume the output unchanged.

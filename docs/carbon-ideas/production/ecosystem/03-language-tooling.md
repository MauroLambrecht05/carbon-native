# Type Generation, LSP, tsserver Plugin

## Why this is Tier 0

The DSL's selling pitch is "string-typed FFI becomes typed FFI." That promise is hollow if the typing only kicks in at `babel build`. Refactor safety, autocompletion, goto-definition, and `@needs` drift detection all live in the editor or nowhere. Tauri ships a tsserver plugin for `invoke` autocompletion as of recent versions; Carbon's bar is higher because Carbon's DSL has *more* compile-time meaning to surface.

## Pillar location

New top-level folder: `language/`.

```
language/
├─ typegen/           # plugin.toml → .d.ts
├─ tsserver-plugin/   # in-process VS Code/Cursor TS server extension
├─ lsp/               # standalone LSP for non-TS hosts (Helix, Zed, Neovim)
├─ diagnostics/       # shared rule engine — reused by Babel, LSP, tsserver
└─ vscode-ext/        # publishes the bundle; commands; debugger glue
```

Crucial decision: **the diagnostics engine is one library**, used by all three call sites. It must not be reimplemented per host. ESLint made the opposite mistake; the Carbon equivalent should be a single `@carbon/diagnostics` crate (or TS module) called from Babel, the tsserver plugin, the LSP, and CI lint.

## `plugin.toml → .d.ts` pipeline

Every plugin has a manifest: commands, events, arg/return schemas, declared permissions. A code generator emits, per plugin:

```ts
// generated: types/plugins/sysinfo.d.ts
declare module "carbon:plugin/sysinfo" {
  export const cpu: () => Promise<number>;       // command
  export const events: { "cpu-changed": Channel<number> };
  export const __permissions: ["sysinfo:read:cpu"];
}
```

The Babel plugin emits *imports* against `carbon:plugin/sysinfo` from `native fn sysinfo.cpu`; the typechecker resolves them via the generated `.d.ts`. This means **TypeScript itself enforces FFI typing without any custom checker** — the only compile-time work the DSL has to do is rewriting and permission collection. This is the single highest-leverage architectural choice in the language tooling pillar.

The generator runs in three modes: one-shot (`carbon types`), watch (`carbon dev`), and on-demand from the LSP (when `plugin.toml` changes, regenerate).

## Tsserver plugin

A tsserver plugin (loaded via `compilerOptions.plugins`) intercepts the language service. Responsibilities:

1. **Surface DSL constructs.** `native fn`, `draw`, `on`, `using` aren't valid TS. Pre-process the file in-memory with the Babel pass *before* tsserver sees it; map errors back via source maps. This is what `vue-tsc` and `svelte-language-tools` do.
2. **`@needs` diagnostics.** If a component calls `fs.read` but its file lacks `@needs("fs:read")`, that's a hard error before the dev hits save. Permission *drift* is the failure mode here.
3. **Plugin event-name autocomplete** in `on plugin.<TAB>`.
4. **Goto-definition into Rust plugin sources.** Map `native fn sysinfo.cpu` → the `#[command] fn cpu()` in the plugin crate. Requires plugin source maps emitted by the SDK.

## Standalone LSP

For editors that don't use tsserver (Zed pre-TS-everywhere, Helix, Neovim minimalist setups). Wraps the same diagnostics engine; speaks the standard LSP protocol. Should be a thin shell around the shared library — at most a couple thousand lines.

## Diagnostics worth surfacing

- Permission drift (above) — error.
- Unused `@needs` — warning.
- `native signal` without cleanup site — warning (the Babel pass should make this impossible, but defense in depth).
- `using` handle escapes its block — error.
- `draw {}` block calls a non-draw function — error.
- Plugin not in lockfile (see doc 08) — error.

## v1 vs later

**v1:** typegen + tsserver plugin + VS Code extension + permission-drift diagnostic. Goto-def into Rust by line/file (not symbol-resolved).
**Later:** standalone LSP, symbol-resolved goto-def via `rust-analyzer` integration, refactorings ("inline native fn", "extract to plugin").

## Risks & dependencies

- Source-map fidelity from DSL → TS → Skia. If errors point at the wrong line, the dev experience collapses. Invest here early.
- Tsserver plugin loading is fragile; the Vue team has rebuilt this layer twice. Track their work.
- Depends on: stable plugin manifest schema (SDK), DSL Babel plugin emitting trustworthy source maps.

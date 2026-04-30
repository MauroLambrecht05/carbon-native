# tsserver plugin (VS Code editor integration)

The tsserver plugin is the piece of editor integration that takes carbon-native's DSL constructs from "they exist at build time" to "they exist while the developer is typing." Without it, autocomplete on `nativeFn` doesn't work, hovering a `@needs` annotation shows nothing, and permission drift between code and manifest is invisible until the next `carbon build`. With it, every editor that loads tsserver plugins (VS Code, Cursor, Windsurf, recent JetBrains products, anything that wraps the TypeScript language service) gets autocomplete, diagnostics, and goto-definition for the carbon-specific parts of the language.

The standalone-LSP question — what about Helix, Zed, Neovim, editors that don't use tsserver — is `lsp-strategy.md`. This file is about the tsserver plugin specifically, which covers somewhere around 90-95% of the JavaScript developer market by editor share.

## Why this exists

The DSL's whole pitch is that string-typed FFI becomes typed FFI. `import { cpu } from "carbon:plugin/sysinfo"` resolves to a TypeScript declaration that tsc actually checks. The Babel pass rewrites surface syntax (`nativeFn sysinfo.cpu` and similar shapes) into typed imports. The build pipeline checks types. CI checks types. Build-time errors are typed errors.

That promise is hollow if the typing only kicks in at `carbon build`. The developer writes `nativeFn sysinfo.cpu` and gets:

- No autocomplete on the plugin name (did they remember it's called `sysinfo`?).
- No autocomplete on the command (`cpu`? `cpuLoad`? `getCpuPercent`? what's the actual name?).
- No type-check on the arguments (`cpu(123)` — wait, does it take an argument?).
- No hover documentation (what does this command do?).
- No goto-definition (where is this command implemented in the plugin source?).
- No drift detection on `@needs` (the developer added a `fs.read` call but forgot the `@needs("fs:read")` annotation; the next build fails).

The build pipeline catches all of these eventually. But "eventually" means "after I save and run `carbon build` and read the error." The right place to catch them is in the editor, before save, while the developer is still typing. That's what tsserver plugins do for normal TypeScript; we need the same coverage for carbon-specific syntax.

This connects to `05-build-pipeline/type-generation.md`, which is about the `plugin.toml → .d.ts` codegen pipeline. Type generation produces the declarations; the tsserver plugin makes the editor *see* them in carbon-flavoured contexts where vanilla tsc would not.

## What the plugin does

Five things, roughly in order of value-per-implementation-cost.

### 1. Surface DSL constructs to tsserver

`nativeFn`, `draw`, `on`, `using`, `worker fn`, `@needs`, `asset` — none of these are valid TypeScript syntax. If we feed a raw `.tsx` file with these constructs to tsserver, it errors immediately on the syntax it doesn't recognise. The fix is the same approach Vue's `vue-tsc` and Svelte's `svelte-language-tools` take: pre-process the file in memory through the Babel pass *before* tsserver sees it, then map errors and locations back via source maps.

So the plugin intercepts at the language-service level. When the editor opens a `.tsx` file, the plugin snapshots the buffer, runs the carbon Babel pass over it, hands the rewritten TS to tsserver, and translates everything tsserver returns (diagnostics, completions, hover info, goto-definition) back into the original buffer's coordinate system.

This is the load-bearing piece. Without it, every other piece either doesn't work or has to reinvent its own parsing path.

The cost is non-trivial. Source-map fidelity has to be excellent — if errors point at the wrong line, the editor experience collapses. The Vue team has rebuilt this layer twice and it's still occasionally wrong on edge cases. We should plan to invest in it once and keep investing.

### 2. Autocomplete on plugin names and commands

When the developer types `nativeFn ` (note the trailing space, or the beginning of a manifest-resolved import), the editor should suggest available plugins. When they continue with `nativeFn sysinfo.`, it should suggest commands (`cpu`, `memory`, `uptime`, etc.).

Implementation: the tsserver plugin reads the project's `carbon.toml` and the lockfile, walks each plugin's resolved `plugin.toml`, and turns the discovered command list into completion entries. The completions surface the command's documentation (from `plugin.toml`'s description fields) in the hover preview.

This is the most-developer-visible feature of the plugin. It's also the easiest to demonstrate: in a recording of "writing a carbon-native app," the autocomplete dropdown popping up with plugin commands is the moment a viewer goes "oh, that's nice."

Tauri's tsserver plugin (recent versions) does the equivalent for `invoke` autocompletion. Carbon's bar should be at least as good.

### 3. `@needs` permission-drift diagnostics

This is the differentiator. Carbon's security story rests on capability declarations being a *derived* artifact — collected from `@needs` annotations, written into a lockfile, checked at build time. The build pipeline catches drift. But the developer wants drift caught *while typing*, not after a save-and-build cycle.

Concretely, if a function calls `fs.read("/etc/passwd")` but its file lacks `@needs("fs:read", { paths: ["..."] })`, the diagnostic shows up inline:

> `M2401: capability fs:read used without declaration. Add @needs("fs:read", { paths: ["..."] }) to the file or wrap this call in a function that declares it.`

Click the diagnostic, see a quick-fix that inserts the annotation. The drift never reaches a commit.

Implementation: a tree-walk over the parsed module that collects "called functions and their required capabilities" (from the type information; FS APIs are typed with capability annotations) versus "declared capabilities" (from `@needs` annotations on enclosing scopes). The diff is the diagnostic.

The tree-walk has to call into the **shared diagnostics engine** (`lsp-strategy.md` discusses why this matters). The same logic runs at Babel-time, at tsserver-time, at LSP-time, at CI-lint-time. Drift between those four times would be a worse bug than the drift the system is trying to catch.

### 4. Hover documentation and goto-definition

Hover on a `nativeFn` name → see the command's signature, doc string, and the source location in the plugin's Rust source. Goto-definition jumps to the `#[command]` function in the plugin's lib.rs.

Implementation: the typegen pipeline (`05-build-pipeline/type-generation.md`) emits the doc strings from `plugin.toml` and the source locations from the plugin's source crate. The tsserver plugin surfaces them.

Goto-definition into the Rust plugin source needs source maps from the SDK. v1.0 might ship with line-and-file goto (jumps to the right file, not the right symbol within it); symbol-resolved goto via rust-analyzer integration is v1.x.

### 5. Other diagnostics worth surfacing inline

A short list, all backed by the shared diagnostics engine:

- **Unused `@needs`** — warning. The file declares a capability it never uses.
- **`native signal` without cleanup site** — warning. Subscriptions need disposal; the Babel pass should make this hard, but defense in depth.
- **`using` handle escapes its block** — error. Resource handles can't outlive their scope.
- **`draw {}` block calls a non-draw function** — error. Inside `draw`, only draw-side functions are valid.
- **Plugin not in lockfile** — error. The code references a plugin that isn't locked, so the build won't be reproducible.

Each diagnostic ships with a remediation message and, where possible, a quick-fix.

## How the plugin loads

VS Code (and editors that wrap tsserver) load tsserver plugins via the `compilerOptions.plugins` field in `tsconfig.json`:

```json
{
  "compilerOptions": {
    "plugins": [
      { "name": "@carbon/tsserver-plugin" }
    ]
  }
}
```

The plugin is shipped as an npm package. The carbon-native VS Code extension installs the package and configures `tsconfig.json` automatically when the user runs the "Carbon: setup project" command. Manual setup is also documented for editors where the extension isn't available.

The plugin loads in the same Node.js process as tsserver, which means it has access to the file system (to read `carbon.toml`, the lockfile, plugin manifests) and to incremental tsserver state (so its work amortises across keystrokes). Communication with the rest of the tooling is "shared filesystem and shared types" — the plugin reads the same generated `.d.ts` files that the build pipeline produces.

## The VS Code extension

The tsserver plugin is one piece of the VS Code extension. The full extension also ships:

- **Syntax highlighting** for DSL constructs (`@needs`, `draw`, etc.). TextMate grammar; same approach as every other framework's VS Code extension.
- **Snippets** for common patterns (`carbon-app`, `carbon-component`, `carbon-needs-fs-read`).
- **Commands** for project setup, plugin generation, and capability inspection (`Carbon: install plugin`, `Carbon: show capabilities`).
- **Debugger configuration** — a launch.json template for attaching VS Code's JS debugger to a `carbon dev --inspect` session (assumes Option A from `cdp-shape-question.md`).
- **Inspector launcher** — a one-click "open inspector" command that opens the carbon devtools (`inspector-panels.md`).

The extension is published to the VS Code Marketplace under the carbon-native publisher account. Update cadence matches the framework's minor releases.

## Effort

Per the triage synthesis (CLI-3), 6 weeks for the typegen + tsserver-plugin combination, with the standalone LSP adding 3 weeks on top. That's a real M-to-L commitment.

A realistic phasing for the tsserver-plugin specifically:

- Week 1-2: language-service interception (the load-bearing #1 piece). The Babel pre-pass, the source-map round-trip. Unit-tested against the Vue and Svelte equivalents to catch known foot-guns.
- Week 3: autocomplete on plugin names and commands (#2). Demo-able milestone.
- Week 4: `@needs` drift diagnostics (#3) — mostly downstream of the shared diagnostics engine, which has to exist first.
- Week 5: hover and goto-def (#4). Source maps from the typegen pipeline plumbed through.
- Week 6: other diagnostics (#5), VS Code extension polish, marketplace publish.

If the shared diagnostics engine isn't ready, weeks 4-5 slip until it is. The shared engine is a dependency for `lsp-strategy.md` too, so it's worth getting right early.

## Connections to other epics

This file is connective tissue. It depends on:

- `05-build-pipeline/type-generation.md` — the `plugin.toml → .d.ts` pipeline. Without typegen, there's nothing for the plugin to surface.
- `04-security-and-capabilities/capability-codegen.md` — the `@needs` collection logic and the lockfile shape. Drift detection rides on these.
- `03-plugin-system/distribution-format.md` — the plugin manifest schema. The plugin reads it.
- The shared diagnostics engine, discussed in detail in `lsp-strategy.md`.

It informs:

- `01-cli/dev-loop.md` — the inspector-launcher command and the `carbon dev --inspect` integration.
- `lsp-strategy.md` — the standalone LSP shares the diagnostics engine and reuses much of the language-service interception work.
- `15-documentation-and-onboarding/` — the editor setup story is part of the onboarding flow.

## What this plugin does NOT do

A few non-goals worth being explicit about.

**Does not refactor across files.** "Inline this `nativeFn`" or "extract this component to its own file" are nice-to-haves but not v1 scope. Per the source material, refactorings ship later (v1.x or v2). v1.0 is autocomplete + diagnostics + hover + goto-def.

**Does not check Rust plugin source.** The plugin reads `plugin.toml` and the generated `.d.ts`; it doesn't try to typecheck Rust. Goto-def into Rust opens the file at the right line; that's it. Symbol-resolved Rust integration via rust-analyzer is a future feature.

**Does not run the Babel pipeline beyond what's needed for tsserver.** The tsserver plugin's job is "make the editor work"; the actual build is `carbon build`. Don't conflate the two — performance suffers if tsserver tries to do the full build pipeline on every keystroke.

**Does not replace the framework's own runtime checks.** A `@needs` drift the editor missed (because the file wasn't open, because the plugin hadn't loaded, etc.) is still caught at build time. The editor diagnostic is the first line of defense, not the only one.

**Does not phone home.** No telemetry. No "we'd love to know which plugins you're using." Per the security guardrails, never. The plugin reads only what's in the project's filesystem.

## Risks and what to watch

**Source-map fidelity.** Errors that point at the wrong line wreck the developer experience. The Vue team has rebuilt this layer multiple times. Plan for ongoing investment, not "ship and forget."

**tsserver plugin loading is fragile.** Different editors load tsserver plugins differently; some don't load them at all unless explicitly told. The Vue and Svelte teams have documented their setup pain extensively. Steal their docs and their CI setup tests.

**TS version drift.** tsserver's plugin API is mostly stable but does change with major TypeScript versions. We pin a TS-version range; we test against the next-version beta. Same shape as plugin-ABI versioning in `03-plugin-system/versioning-policy.md`.

**Performance on large projects.** The Babel pre-pass runs on every keystroke (debounced). On a 5000-file project, this can become visible if not careful. Plan for incremental processing — only re-process the file the developer is editing, not the whole project. Cache aggressively.

**The shared diagnostics engine has to actually be shared.** It is tempting to write the editor's drift detection slightly differently from the build pipeline's drift detection ("just for now"). Then they diverge. Then the editor says "no problem" and the build says "error" and the developer is rightfully furious. The fix is: one library, four call sites, and a CI test that runs each diagnostic through all four call sites and asserts identical output. Set this up early.

## Open sub-questions

1. **Does the plugin support `.tsx` files only, or also `.ts` and (eventually) some `.carbon` file extension?** v1.0: `.tsx` only (the canonical carbon source extension). A `.carbon` extension is debated in `06-dsl/`; the tsserver plugin would extend trivially.
2. **Where does the plugin live in the monorepo?** Probably `packages/tsserver-plugin/` and `packages/vscode-extension/` as separate npm packages, sharing a `packages/diagnostics-engine/` library. Final layout pending decisions in `01-cli/language-choice.md`.
3. **Does the plugin support the JetBrains TS language service variants?** Recent IntelliJ / WebStorm / RustRover use tsserver under the hood; the plugin should "just work" there. JetBrains' older Java-based TS implementation is a separate plugin entirely; out of scope for v1.
4. **What does the plugin do for files outside a carbon project?** Nothing. The plugin no-ops if it can't find a `carbon.toml` upward in the directory tree. Avoid the failure mode where a JS user opens an unrelated TS project and gets weird diagnostics from a plugin that thinks everything is carbon.
5. **Cursor / Windsurf / AI-coding editors specifically?** They wrap VS Code's tsserver setup; the plugin loads transparently. We don't do anything AI-specific in v1.0; that's `14-ai-and-tooling/`.
6. **What's the migration path for someone with an existing `tsconfig.json`?** The "Carbon: setup project" command merges into the existing config rather than overwriting. Tested.

These can wait. The five-feature commitment above is what v1.0 needs to ship.

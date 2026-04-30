# `@needs` — the capability collector

`@needs("fs:read:./assets", "net:https://api.example.com")` is the most load-bearing single construct in the carbon-native DSL. It is the connection point between the code that uses a capability and the lockfile that the host enforces. Without it, the capability story collapses to "the developer hand-writes a manifest and remembers to update it" — which is what Tauri v2 does today, and which is exactly the UX wart we said in `00-the-frame/the-five-load-bearing-bets.md` (Bet 4) we wanted to fix.

This file describes what `@needs` does, why it earns its weight, what the implementation looks like, and what survives in every flavour of the DSL decision in `keep-subset-or-kill.md`.

## What it does

The decorator carries a list of permission strings that the function or class it decorates needs at runtime. The Babel pass strips the decorator from the AST (so it doesn't ship in the runtime bundle) and pushes the strings into a per-build collector. At the end of the build, the collector flushes a manifest (`dist/.permissions.json`) that the CLI cross-checks against the app's declared `[capabilities]` and that the host enforces at the IPC boundary.

The grammar of a permission string, from `carbon-ideas/DSL/docs/04-permissions.md`:

```
perm     ::= category ":" subject (":" arg)?
category ::= "fs" | "net" | "shell" | "clipboard" | "notifications" | "plugin" | <custom>
subject  ::= "read" | "write" | "exec" | "*" | <plugin-name> | <url-host>
arg      ::= <path> | <url-pattern> | <plugin-cmd>
```

Examples that show the shape:

- `@needs("fs:read:./assets")` — the function may read files under `./assets`.
- `@needs("net:https://api.example.com")` — the function may fetch from that origin.
- `@needs("shell:exec:git")` — the function may invoke `git` as a subprocess.
- `@needs("plugin:sysinfo")` — the function uses the `sysinfo` plugin (which transitively grants whatever `sysinfo`'s manifest declares).

The decorator can attach to function declarations, function expressions, arrow functions, class declarations, and `export default` declarations. A file-level `@needs` is encoded by attaching the decorator to the first top-level item in the file. There is no `@@needs` form because TypeScript's parser doesn't accept it.

## Why it's the highest-leverage construct

Three reasons make this the load-bearing piece of the DSL.

**It is the only place capability information enters the build from source code.** Plugin-implied capabilities come from each plugin's manifest. Direct capabilities (raw `fs:read`, `net:https://...`) come from `@needs`. Without the decorator, raw capabilities have to be declared somewhere outside the source — a `carbon.toml` table, or a `capabilities/*.json` file the developer hand-edits. Either way, the source code and the manifest drift. `@needs` makes that drift impossible by construction: the source *is* the declaration.

**It is the build-time enforcement point.** `dist/.permissions.json` is generated, not authored. The CLI compares it against the app's declared `[capabilities]` table and either prompts the developer to update (in interactive mode) or fails the build (in CI). A reviewer looking at a PR sees the lockfile diff: "this PR added `net:https://malicious.example.com` to the permission set, why?" That reviewer experience is the actual security feature. Without `@needs`, the reviewer has to grep the diff for runtime calls and figure out the implied capabilities themselves — which they won't, reliably.

**It is the connection point to capability codegen.** The work in `04-security-and-capabilities/capability-codegen.md` depends on this collector. The capability lockfile is what the host loads at startup and what the IPC boundary checks each call against. Removing `@needs` means the lockfile is hand-written, which means the lockfile is wrong, which means the IPC boundary is enforcing a capability set that doesn't match what the code actually does. The whole "capability codegen as derived artifact" thesis collapses.

These three reasons compound. `@needs` is cheap to implement, hard to replace, and load-bearing for a load-bearing bet. That's the rare combination where keeping a feature is obviously right.

## Implementation shape

The visitor in `carbon-ideas/DSL/babel-plugin/src/visitors/needs-decorator.ts` is roughly 50 lines. The interesting work is in `permission-set.ts`, which:

- normalises strings (lowercase category, strip trailing slashes, sort alphabetically before serialisation);
- validates the grammar (single colon between category and subject; known category, or unknown-but-explicitly-opted-in via `unsafePermissionCategories`);
- records the source location of each permission for the `sources` field of the lockfile;
- emits structured diagnostics with `did you mean` suggestions for common typos (`fs::read` → "expected single colon"; `foo:bar` → "unknown category 'foo' — known: fs, net, shell, clipboard, notifications, plugin").

The collector is per-build, keyed on the canonicalised path of `carbon.config.ts`. A monorepo with multiple carbon apps gets multiple collectors. The CLI's `BuildContext.flush()` writes the lockfile after Babel returns; the visitor doesn't write files itself.

There is one subtle implementation detail. TC39 decorators have two flavours: legacy (Stage 1, the one TypeScript shipped years ago) and modern (Stage 3, the one Babel now defaults to with `legacy: false, version: "2023-05"`). `@needs` works under both, but the AST shapes differ. The visitor's recogniser needs to handle both — or, more precisely, the build pipeline needs to commit to one and the visitor handles that one. Modern decorators are the right pick: they're the standardised shape, they're TypeScript 5.0+'s default, and they handle class fields cleanly. The reference implementation is written against the modern shape.

## What "TC39 decorator, no preprocessor needed" means in context

A decorator is a syntax TypeScript already accepts. There is nothing carbon-specific about writing `@needs(...)` on a function. The parser reads it. The IDE understands it. Go-to-definition works on the `needs` identifier. Hover shows the import. ESLint rules run normally. Prettier formats it normally. There is no carbon-native-flavoured-syntax for the developer to learn.

This is the full extent of carbon-native's contribution to the syntax: nothing. The decorator name `needs` is just an identifier. The Babel visitor matches `Decorator { expression: CallExpression { callee: Identifier("needs") } }` and does its work. Replace `needs` with `@CarbonCapabilities(...)` or `@RequiresPermissions(...)` and nothing about the design changes; only the cosmetic name changes.

This is the asymmetry called out in `keep-subset-or-kill.md`: standard-syntax-plus-Babel-visitor is cheap. Standard-syntax-plus-Babel-visitor that delivers a load-bearing differentiator is the rare positive corner of the cost-benefit space.

## What survives in each DSL choice

In Option A (keep all eight), `@needs` ships exactly as specified. It interoperates with `native fn`, `native signal`, and `on` references — each of those references contributes plugin-implied capabilities to the same collector that `@needs` writes to.

In Option B (subset to five), `@needs` ships exactly as specified. The plugin-implied capability collection moves to a visitor that walks `import` declarations from `@plugins/<name>` and contributes the manifest's declared permissions automatically, instead of being implied by `native fn`. The behaviour is the same; the trigger shape changes.

In Option C (kill entirely), `@needs` does not ship. Capabilities are declared in `carbon.toml`'s `[capabilities]` table, hand-written. The drift problem returns. This is the choice that costs us Bet 4.

The "this construct survives any subset" property is exactly why it's the load-bearing one. The decision in `keep-subset-or-kill.md` is essentially "do we ship `@needs` plus a few other things, or do we kill the DSL entirely" — `@needs` is the floor, not the ceiling.

## Diagnostics

The reference implementation defines four diagnostic codes for `@needs`:

- **NDS001** — invalid permission grammar (`@needs("fs::read:x")`: "permission 'fs::read:x' — expected single ':' between category and subject").
- **NDS002** — unknown category (`@needs("foo:bar")`: "unknown permission category 'foo' — known: fs, net, shell, clipboard, notifications, plugin").
- **NDS003** — non-literal argument (`@needs(VARIABLE)` or `@needs(...spread)`: "@needs() arguments must be string literals" / "@needs() does not accept spread arguments").
- A fourth, unnumbered, kicks in for permissions that pass grammar validation but reference something the build can't verify (an unknown plugin name in a `plugin:<name>` permission, for instance). This is a *warning*, not an error, because the plugin might be added later in the build and we'd be wrong to fail the user mid-edit.

The `did you mean` suggester runs Levenshtein-1 over the closed category set. For permissions like `fs:reed:./logs` it suggests `fs:read:./logs`. For unknown plugin names it suggests against the declared-plugins set in `carbon.toml`. Suggestions are conservative — only suggest if the edit distance is small relative to the input length.

In `carbon dev` mode, NDS001 and NDS002 are warnings (so an in-progress edit doesn't crash the dev loop). In `carbon build` they're hard errors. NDS003 is always an error because there's no recoverable interpretation.

## Connection to capability codegen

The decorator collects strings; the collector emits `dist/.permissions.json`; the CLI's bundler step reads that and produces the final capability manifest baked into the `.carbon` bundle header. The host loader reads the header before running any TS code and refuses to load a bundle whose declared capabilities don't match the runtime grants in the user's `carbon.toml`.

The full pipeline:

```
source @needs(...)  →  BuildContext.permissions  →  dist/.permissions.json
                                                         ↓
                                                  CLI bundler
                                                         ↓
                                  carbon.toml [capabilities] ←→ generated lockfile
                                                         ↓
                                                .carbon bundle header
                                                         ↓
                                                  host loader
                                                         ↓
                                            IPC boundary enforces per call
```

The work to actually do the enforcement and the lockfile-vs-manifest reconciliation is `04-security-and-capabilities/capability-codegen.md`. From the DSL's perspective, the contract is "we collect the strings, we hand you a JSON file." The rest is downstream.

## Permission inheritance and transitivity

A non-trivial part of the collector's work is figuring out implied capabilities.

Direct: every string arg of every `@needs(...)` decorator. Easy.

Implied by plugin reference: when the code references a plugin command (via `native fn`, or via a typed import in Option B), the plugin's manifest is loaded and its declared permissions are added to the collector. If `sysinfo` declares `[permissions] fs = ["read:/proc"]`, the app's permission set acquires `fs:read:/proc` automatically. This is what makes the developer experience nice — they don't have to know that `sysinfo` reads `/proc`; the framework handles it.

Transitive: if a plugin declares `[plugin-deps]` listing other plugins it loads, those plugins' permissions flow up too. The collector walks the graph.

Subsumption: `fs:read:*` subsumes `fs:read:./assets`. The lockfile keeps both for traceability (the `sources` field tells the auditor which file declared each), but the *effective* set used by the host is normalised — when a wider permission is present, the narrower one is dropped from the enforcement check.

The full algorithm is in `carbon-ideas/DSL/docs/04-permissions.md§Collection algorithm`. It's a few hundred lines of careful set arithmetic; nothing exotic.

## What the lockfile actually looks like

```json
{
  "version": 1,
  "permissions": [
    "fs:read:./assets",
    "fs:read:/proc",
    "net:https://api.example.com",
    "plugin:my-plugin",
    "plugin:sysinfo"
  ],
  "sources": {
    "fs:read:/proc": [
      { "kind": "implied", "via": "plugin:sysinfo" }
    ],
    "fs:read:./assets": [
      { "kind": "direct", "file": "src/App.tsx", "line": 12 }
    ]
  }
}
```

The `sources` field is what makes the reviewer experience work. A reviewer looking at a PR diff sees: "this PR added `net:https://malicious.example.com` declared at `src/Auth.tsx:42`." They jump to that file, see the `@needs(...)` line, decide whether the capability is justified. The connection from "lockfile changed" to "code changed" is direct.

This is the dimension on which carbon-native genuinely beats Tauri v2. Tauri's `capabilities/*.json` files have no `sources` field because the developer wrote them by hand — there's no provenance to record. Carbon's lockfile has provenance because the build derived it. The reviewer's question "why does this app have this capability?" has a one-line answer.

## Comparable patterns elsewhere

A few projects have shipped versions of this idea, with different tradeoffs.

**Tauri v2 capabilities** are hand-written JSON files. The developer maintains them. Drift between code and capabilities is caught only by deny-by-default at runtime ("call denied: missing capability X"). The Tauri team has acknowledged this is a UX wart they'd redesign if they could.

**Cap'n Proto's capability-typed RPC** carries capabilities as values in the wire format. Each call is type-checked against the capability the caller holds. This is much stricter than carbon-native's approach (we type-check at build, not at every call), but at higher cost — every call has to carry a token.

**Flatpak's manifest** is hand-written `org.example.App.yml` declaring filesystem and network access. Same shape as Tauri's. Same drift problem.

**Android's `AndroidManifest.xml`** is hand-written. Permissions are declared once and granted at install time. This works because Android's developer audience accepts that the manifest is a separate artifact from the code.

**Cedar policy language** is what an actually-strict capability system looks like. Hand-written rules, formally verified evaluator, separate trust tier. Overkill for our case (per the triage, "Cedar is the right answer at 1000+ plugins; we're nowhere near"). Worth knowing about as the shape we'd graduate to if/when scale demands it.

The pattern across these: hand-written capability declarations are the historical default, drift is the historical cost, and codegen-from-source is the obvious fix that hasn't been shipped at this scale yet. `@needs` is the simple version of that fix.

## Performance

The visitor is essentially free. Decorator decoration runs once per top-level declaration the user wrote. Permission strings go into a `Set<string>`. The collector's per-build state is a few KB. The lockfile flush is a JSON write at the end of the build. The capability check at runtime is per-IPC-call but is integer-indexed (per `04-security-and-capabilities/capability-handles.md`), so it's around 1 ns each. None of this shows up on any profile.

## Migration story for monorepos

A monorepo with multiple carbon apps and shared library code needs to handle `@needs` in shared code carefully. A function in a shared package that uses `fs.read` should declare `@needs("fs:read:...")` even though it doesn't know which app will consume it. The collector treats shared-library `@needs` the same as app-local `@needs`: when the app imports the shared function, the import-resolution pass walks the imported module's `@needs` decorations and adds them to the consuming app's set.

This is a non-obvious property. It means a developer can audit a shared library by reading its `@needs` declarations without having to grep for raw filesystem calls. It also means a shared library that adds `@needs("net:*")` propagates that capability to every consuming app, which is exactly the kind of thing a reviewer should notice.

## Open sub-questions

1. **Decorator vs JSDoc tag.** TC39 decorators (Stage 3) are the recommended shape. JSDoc tags (`/** @needs ... */`) would be more boring and would not depend on TS 5.0+'s decorator default. Default: decorator. JSDoc is a fallback if decorator stability becomes a problem.
2. **Should `@needs` accept template-literal arguments?** Today the visitor requires string literals. Template literals would let users compute permission strings, but that breaks the build-time-validation property — we can't analyse what the template will resolve to at runtime. Default: no template literals.
3. **Should `@needs` propagate up through re-exports?** Today the analysis is import-driven: a `import { foo } from "lib"` walks `lib`'s `@needs`. What about `export * from "lib"`? Probably yes — the consuming app does inherit the capability when it uses the re-exported function — but the collector implementation needs care.
4. **What about `@needs` on a method, where the surrounding class isn't decorated?** Today the decorator attaches to the bearer; method-level capability tracking is finer-grained than class-level. The visitor handles both. Whether the lockfile records "method X needs Y" vs just "the file uses Y" is a presentation question. Default: file-level granularity in the lockfile, with method-level provenance in `sources`.
5. **Do we ship a `@needs.optional("...")` form for capabilities the function uses only conditionally?** Useful if a function has a fast path that doesn't need network and a fallback that does. Today the design is "all-or-nothing": if the function ever uses `net:https://...`, it declares it. Optional capabilities are a v2 idea.

These can wait. The construct as specified ships in any DSL choice that keeps a DSL at all.

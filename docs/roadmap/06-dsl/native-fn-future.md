# Choice: keep `native fn x = a.b` keyword form, or replace with typed imports?

This is the highest-impact CHOICE inside the DSL subset question. `native fn` is the construct that buys app authors the most syntactic ergonomics — a one-line declaration that produces a typed, validated, capability-collecting wrapper for a plugin command call. It is also the construct most expensive to ship, because the keyword form requires the textual preprocessor (`carbon-ideas/DSL/babel-plugin/src/preprocessor.ts`) that's the single ugliest piece of the build pipeline.

There are two real options. Either we keep the keyword form (and the preprocessor with it), or we replace it with a typed-import shape driven by the existing type-generation pipeline. Both produce code that's type-checked by `tsc`, both produce capability-collected wrappers, both produce identical runtime behaviour. The differences are in source-code ergonomics, contributor onboarding, and what the build pipeline has to maintain.

This document lays out both options and the question for you to decide. **It does not pre-decide.** When you've chosen, tell me which option, and I'll write the consequences across the rest of this folder and into `03-plugin-system/type-generation.md`.

## What `native fn` does today

The keyword form, from `carbon-ideas/DSL/docs/01-syntax.md`:

```tsx
native fn ping = my-plugin.ping;
native fn echo = my-plugin.echo;

const reply = await echo({ message: "hi" });
//    ^? { greeting: string; message: string; length: number }
```

After the textual preprocessor and the Babel visitor, this becomes:

```ts
import type { Commands } from "@carbon/types/plugins/my-plugin";
import { __invokeTyped } from "@carbon/dsl-runtime";

const ping = __invokeTyped<Commands["ping"]["args"], Commands["ping"]["reply"]>(
  "my-plugin::ping",
);
const echo = __invokeTyped<Commands["echo"]["args"], Commands["echo"]["reply"]>(
  "my-plugin::echo",
);
```

The visitor's contribution:

- validates that `my-plugin` is declared in `carbon.toml`'s `[plugins]` (else `NFN001`);
- validates that `ping` and `echo` are commands in the plugin's manifest (else `NFN002`, with a `did you mean` suggestion against the manifest's command list);
- adds `plugin:my-plugin` to the per-build `@needs` collector;
- ensures the typed import (`@carbon/types/plugins/my-plugin`) is declared in the file;
- emits the `__invokeTyped` call with the wire channel `"my-plugin::ping"`.

The textual preprocessor's contribution:

- rewrites `native fn ping = my-plugin.ping;` (which is not valid TS) to `native: { fn: ping = __native_fn__my_$M$_plugin__ping };` (which parses as a labelled statement with a synthesised identifier);
- the kebab in `my-plugin` is encoded as `_$M$_` in the synthesised identifier so the result is a valid TS identifier;
- the visitor decodes the synthesised identifier to recover the original plugin and command names;
- column offsets are preserved by padding with spaces where the rewrite is shorter; on the `draw F` and `worker fn` cases, a 1-character drift can occur.

The whole construct's value is the ergonomic shape: one line per command instead of three (typed import + `__invokeTyped` call + capability annotation). The keyword form looks like a language construct rather than an idiom.

## What a typed-import replacement looks like

The alternative shape, from the triage's recommendation and from `carbon-ideas/production/babel-and-modules/04-node-plugin-model.md`:

```tsx
import { ping, echo } from "@plugins/my-plugin";

const reply = await echo({ message: "hi" });
//    ^? { greeting: string; message: string; length: number }
```

The build's contribution:

- the type-generation pipeline (`carbon plugin sync`) generates `.carbon/types/plugins/my-plugin.d.ts` with `ping` and `echo` declared as functions with their typed signatures, sourced from the plugin's manifest and source annotations;
- a small Babel visitor recognises imports from `@plugins/<name>` and contributes `plugin:<name>` plus the plugin's manifest-declared permissions to the per-build collector;
- the `@plugins/<name>` import path is rewired at bundle time to a runtime helper that resolves the command at runtime (`__resolveCommand("my-plugin", "ping")`), with the same wire format `"my-plugin::ping"` going to the host;
- diagnostics for "command doesn't exist" are reported by `tsc` (because the import resolves against a generated `.d.ts` that doesn't have the command) rather than by a custom visitor.

Behaviour at runtime is identical to the keyword form. The bundle's wire calls hit the same IPC channels with the same argument shapes. The host enforces the same capabilities. The only differences are at build time:

- no preprocessor;
- diagnostics for unknown commands come from `tsc`, not from a Babel visitor;
- the developer writes import statements instead of declarations;
- the visitor that walks `import` statements is a few dozen lines, not a few hundred.

## Option A — keep the `native fn` keyword form

Ship the construct as `carbon-ideas/DSL/docs/` specifies. Visitor in `babel-plugin/src/visitors/native-fn.ts` is mostly written. The preprocessor stays.

**What it buys:**

- The most ergonomic shape. `native fn ping = my-plugin.ping;` is one line. The equivalent typed import is `import { ping } from "@plugins/my-plugin";` (also one line, slightly less direct because the developer has to know to import from a synthetic `@plugins/` path).
- The connection between the call and the plugin is visible in the source. A reader sees `native fn ping = my-plugin.ping;` and knows immediately that `ping` calls into `my-plugin`. With imports, the reader sees `ping(...)` and has to look at the import to know where `ping` came from. (This is a tiny win — IDE go-to-definition handles it — but it is a real readability difference for code review.)
- Custom diagnostics. The visitor's `did you mean` suggester uses the parsed manifest, so a typo `my-plugin.pingg` produces "did you mean 'ping'? known commands: ping, echo." `tsc`'s diagnostic for the same typo is "Module `@plugins/my-plugin` has no exported member 'pingg'." Both work; ours is slightly nicer because it lists the alternatives.
- The carbon-native identity stays distinctive. "Carbon apps use `native fn`" is a recognisable line. With imports, the framework looks more like Solid + plugins than like a framework with its own conventions.

**What it costs:**

- The textual preprocessor stays. See `textual-preprocessor.md` for the full discussion of what that costs.
- The visitor is around 350 LOC of careful AST manipulation (decoding the synthesised identifier, reconstructing the plugin/command names, handling the `LabeledStatement → BlockStatement → LabeledStatement → ExpressionStatement → AssignmentExpression` shape). This is real maintenance.
- Migrating the build pipeline to SWC/Oxc/anything-else requires re-implementing the preprocessor in the new substrate. If `05-build-pipeline/babel-future.md` ever decides to move off Babel, this construct is the work that has to be ported.
- Documentation has to teach the keyword form, which is unfamiliar. Every new contributor encounters `native fn name = plugin.command;` and asks "is this a real language feature or a custom thing?" The answer is "custom; here are five paragraphs explaining the labelled-statement preprocessor trick."
- Codemods at major bumps. If we ever change the wire format or the runtime helper signature, the codemod has to rewrite `native fn` declarations in user code. Codemodding decorators or imports is a standard pattern; codemodding labelled-statement abuse is bespoke.
- The keyword form is less compositional with TypeScript's import system. A developer can't say `import { ping as Ping } from "@plugins/my-plugin"` to alias the import; they'd have to write `native fn Ping = my-plugin.ping;`, which is fine but loses the pattern-recognition that aliased imports give. They can't do `import * as MyPlugin from "@plugins/my-plugin"` to get a namespace; the keyword form doesn't have a namespace shape.

**Comparables:**

- **No comparable framework ships a keyword form for plugin command calls.** Tauri uses `invoke('command_name', args)` — a runtime call that's not type-checked at the call site (Tauri v2 added type-generation, but the *call shape* is still `invoke('name')` not `name(...)`). Electron's `ipcRenderer.invoke('channel', args)` is similar.
- **The Stencil decorator approach** (`@Listen('event-name')` on a method) is closer in spirit: a TC39 decorator that binds a method to an event. Carbon's `@needs` already follows that pattern; `native fn` could follow it too (`@plugin('my-plugin') const ping = command('ping')` — but that's now three constructs to learn instead of one).
- **GraphQL codegen + typed-document-node** is the closest comparable for the *codegen* shape. A generated `.d.ts` typed against a plugin manifest, imported from a synthetic path, used as a regular function. Apollo and urql have shipped this for years. It works.

**Effort to ship from current state:** medium. The visitor is mostly written; wiring it into the active build is incremental. The preprocessor exists; it's not currently used. Polish work for `did you mean` suggestions and snapshot tests is real but bounded. Estimate 3–5 weeks.

## Option B — replace with typed imports from `@plugins/<name>`

Drop the keyword form. Drop the preprocessor entry for `native fn`. Wire up the type-generation pipeline so that `import { ping } from "@plugins/my-plugin"` resolves through a `paths` mapping in `tsconfig.json` to `.carbon/types/plugins/my-plugin.d.ts`. The generated `.d.ts` declares the commands as typed functions:

```ts
declare module "@plugins/my-plugin" {
  export const ping: (args: Record<string, never>) => Promise<{ message: string; calls: number }>;
  export const echo: (args: { message: string }) => Promise<{ greeting: string; message: string; length: number }>;
}
```

A Babel visitor walks `import` declarations whose source matches `@plugins/<name>`. For each such import:

- contribute `plugin:<name>` to the `@needs` collector;
- contribute the plugin's manifest-declared permissions (transitively, per the rules in `carbon-ideas/DSL/docs/04-permissions.md`);
- record a `nativeRef` for diagnostics ("plugin X is imported but never used");
- rewrite the import to a runtime helper at bundle time: `import { __resolveCommands } from "@carbon/dsl-runtime"; const { ping, echo } = __resolveCommands("my-plugin");`. This is structurally similar to how Vite handles virtual-module imports.

**What it buys:**

- No preprocessor. The build pipeline becomes fully AST-level. SWC/Oxc port path is unblocked.
- `tsc` does the diagnostic work for unknown commands. "Module `@plugins/my-plugin` has no exported member 'pingg'" is a perfectly serviceable error message — IDE-integrated, code-frame-rendered, recognised by every TS-aware tool.
- The visitor that walks `import` statements is around 80 LOC. Compare to the 350 LOC of `native-fn.ts` plus the preprocessor entry.
- Compositional with TypeScript's import system. `import { ping as Ping } from "@plugins/my-plugin"` works. `import * as MyPlugin from "@plugins/my-plugin"` works. `import type { Commands } from "@plugins/my-plugin"` works for users who want only types.
- Smaller surface for contributor onboarding. A developer who knows TypeScript imports needs no new pattern to learn. They might still ask "what's the `@plugins/` prefix?" but the answer is "it's a path-mapping; these are typed imports for plugin commands" — three sentences instead of five paragraphs about labelled-statement preprocessing.
- The shape matches `04-node-plugin-model.md`'s `package.json:"carbon"` model better. If we ever ship Node-shaped plugins in addition to Rust/Zig plugins, the import shape is the same; the type generator just sources from `package.json:"carbon"` instead of `plugin.toml`.

**What it costs:**

- The keyword form is gone. Existing demo code that uses `native fn` has to be migrated. (Today no shipping app uses `native fn`, so the migration cost is zero now and grows over time the longer we delay the decision.)
- Diagnostics are slightly less rich. `tsc`'s "no exported member" doesn't include the `did you mean` suggestion against the plugin's manifest. We can add a TS language-service plugin (per `10-devtools-and-testing/`) that augments the diagnostic with manifest-aware suggestions, but that's extra work and lives in a different layer.
- The capability collection moves from "implied by `native fn` reference" to "implied by `@plugins/<name>` import." Slightly less obvious to the reader — they have to know that imports from `@plugins/` are special. Mitigated by `did you mean` suggestions when imports from `@plugins/<wrong-name>` fail.
- The "carbon apps use `native fn`" identity is gone. The framework looks more like a normal TS framework that happens to have plugins.
- The runtime resolver `__resolveCommands` is a new piece of glue (around 30 LOC) that routes plugin-command imports to the actual IPC helpers. Today the keyword form emits inline `__invokeTyped` calls with the channel string baked in; the import form needs a resolver to map command names to channels. This is straightforward but it's a new layer.

**Comparables:**

- **GraphQL codegen + typed-document-node.** The typed `.d.ts` + import shape is the same. Apollo and urql ship this. Has been stable for years.
- **OpenAPI codegen → TS client.** Generated typed clients imported from a synthetic path. Same shape.
- **gRPC codegen → TS client.** Same shape.
- **Node's built-in `node:fs` etc.** Same import shape, with a special path namespace. Carbon's `@plugins/<name>` would mirror it.

The pattern is well-established. The "synthetic import namespace + generated `.d.ts`" approach is what every typed-RPC codegen tool ends up with.

**Effort to ship from current state:** medium. The type-generation pipeline (`carbon plugin sync`) is not yet built; that's the larger piece of work. The Babel visitor for `@plugins/` imports is small. The runtime `__resolveCommands` helper is small. Estimate 4–6 weeks, most of it in the type-generation work — but that work is needed regardless of the import-vs-keyword choice (Option A also needs the `.d.ts` generator), so the marginal cost of Option B over Option A is small.

## How they compare on the dimensions that matter

| Dimension | A: keep `native fn` | B: typed imports |
|---|---|---|
| Lines of source per command | 1 | 1 |
| Preprocessor required | yes | no |
| Compositional with TS import semantics | partial (no aliasing, no namespace) | yes |
| Diagnostic for unknown command | custom visitor with `did you mean` | tsc's "no exported member"; can augment |
| Capability inference trigger | `native fn` reference | `@plugins/<name>` import |
| Visitor LOC | ~350 | ~80 |
| SWC/Oxc port path | blocked | unblocked |
| Contributor onboarding | new shape to learn | standard TS pattern |
| Identity differentiator | "carbon has `native fn`" | "carbon has typed plugin imports" |
| IDE go-to-definition | works (custom path mapping) | works (custom path mapping) |
| Codemod cost at major bump | bespoke labelled-statement rewriter | standard import rewriter |

## What the question really is

Stripping away the surface differences: **do you want the keyword form's syntactic distinctiveness, or do you want the standard-TS-shape's portability?**

If "carbon apps use `native fn`" is the framework's identity, Option A is right. We pay the preprocessor cost permanently, we ship a recognisable surface, we pin the build pipeline to Babel for the foreseeable future. The cost is real but bounded.

If "carbon apps look like normal TS, with a clean type-generation story" is the framework's identity, Option B is right. We drop the preprocessor for this construct (which gets us most of the way to Option B in `keep-subset-or-kill.md` automatically), we get a free SWC port path, we onboard contributors faster. The cost is a little less syntactic distinctiveness.

This decision is mostly downstream of `keep-subset-or-kill.md`. If that lands on Option A (keep all eight), `native fn`'s keyword form survives. If it lands on Option B (subset to five), `native fn` becomes typed imports — the question is settled. If it lands on Option C (kill entirely), there are no typed imports at all; plugin commands are runtime-resolved with no type checking.

The only scenario where this decision is independent is if the parent question lands on a hybrid: subset to five constructs but keep `native fn` as the one syntactic exception. That's plausible — `native fn` is the most-used construct in the kitchen demo and the one whose ergonomic value is most visible — but it would require the preprocessor to stay just for this one case. The maintenance asymmetry argument from `keep-subset-or-kill.md` says that's the worst-of-both-worlds shape: pay the preprocessor cost for a single construct's nicer syntax.

## My recommendation if you want one

You said don't pre-decide, so I won't. But I'll flag where I'd lean: Option B (typed imports) wins on every dimension except syntactic distinctiveness, and the distinctiveness was never the load-bearing pitch — the capability codegen was. Typed imports keep the capability collection working (the visitor just walks imports instead of declarations) and lose the preprocessor. If we're already going to subset the DSL per `keep-subset-or-kill.md`, the consistent answer is to subset this construct too.

Option A is what you'd pick if you genuinely think the keyword form is part of the framework's identity. That's a defensible position; it's just one I think the maintenance cost makes hard to sustain over years.

## Prior-art summary by precedent

- **Want to match Tauri's `invoke()`** (untyped runtime call): neither option; Tauri is the shape we're improving on.
- **Want to match GraphQL codegen** (typed import + generator + synthetic namespace): Option B exactly.
- **Want to match Stencil** (TC39 decorators on plain TS): Option B exactly.
- **Want to match Vue's `<script setup>`** (parser-augmenting compiler with growing surface): Option A.
- **Want to match React Compiler** (analyses on standard syntax): Option B.

The pattern is consistent: stable, portable surfaces are typed imports. Distinctive, syntax-rich surfaces require parser-augmenting compilers. The framework's bet on which to be is the parent decision in `keep-subset-or-kill.md`; this file just makes it concrete for one construct.

## Open sub-questions

1. **What's the `@plugins/<name>` runtime resolver shape?** A bundle-time rewrite to `__resolveCommands(name)` is one option; a static import that resolves at the kernel's plugin-load time is another. The static path is faster (no runtime lookup) but requires the bundler to know the plugin map at build time. Default: bundle-time rewrite.
2. **Should the visitor accept `import { ping } from "@plugins/my-plugin/cmd"` (sub-paths)?** Useful if a plugin has many commands and wants to organise them. Today the spec is "all commands at the top level." Default: top-level only for v1; sub-paths in v1.1 if real plugins demand.
3. **What about default exports?** `import myPlugin from "@plugins/my-plugin"` could expose the whole namespace. The generated `.d.ts` would need a default export. Default: named exports only; namespace via `import * as`.
4. **How does the visitor handle re-exports?** A user-side library that does `export * from "@plugins/my-plugin"` should still trigger capability collection. The visitor walks the import graph. Default: yes, walk re-exports.
5. **Diagnostic richness.** Today's `native fn` visitor's `did you mean` suggester is nicer than `tsc`'s. Do we ship a tsserver plugin to augment `tsc`'s diagnostics with manifest-aware suggestions? Probably yes in v1.1; v1 ships with `tsc`'s default messages. This is `10-devtools-and-testing/tsserver-plugin.md` territory.

These can wait until the load-bearing decision is settled.

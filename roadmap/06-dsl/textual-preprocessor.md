# Choice: keep the textual preprocessor, or kill it?

This is the most narrowly scoped CHOICE in the DSL epic, and also the one with the longest reach. The preprocessor is a hundred-line regex pass that runs before `@babel/parser` reads the file. It rewrites five non-standard shapes (`draw F(...) { ... }`, `native fn x = a.b`, `native signal x = a::b`, `worker fn f() { ... }`, `on a.b (p) { ... }`) into labelled-statement-friendly TypeScript so the parser accepts them. Every other piece of the DSL pipeline operates on the AST. This one piece operates on the source string.

The preprocessor is small, well-tested, and works. Its existence is also the single hardest thing about the DSL to evolve, port, or reason about. Killing it would unblock any future SWC/Oxc port of the DSL pass. Keeping it locks the DSL to Babel's pre-parse hook for the life of the framework.

This document lays out both options and the question for you to decide. **It does not pre-decide.** The decision is largely settled by the per-construct CHOICE files in this folder — `native-fn-future.md` decides whether `native fn` keeps its keyword form, `draw-blocks-question.md` decides whether `draw F() {}` keeps its keyword form, and so on. If every per-construct file lands on "drop the keyword form," the preprocessor has nothing left to do and the answer here is automatic. If any one of them lands on "keep the keyword form," the preprocessor stays for that construct. So this file's question is best read as "are we explicitly committing to drop the preprocessor, or are we leaving open the possibility that one or more keyword forms survive?"

When you've chosen, tell me which option, and I'll write the consequences into the per-construct files that haven't been resolved and into `05-build-pipeline/babel-future.md`.

## What the preprocessor does today

The implementation lives in `carbon-ideas/DSL/babel-plugin/src/preprocessor.ts`. It runs inside Babel's `parserOverride` hook, before the parser sees the source. Its core is a regex matched against the line-start of every line:

```
^\s* (native|draw|on|worker)\s+ (fn\s+)?([A-Za-z$_][A-Za-z0-9$_-]*) (\s*\(|\s*=)
```

Lines that match are rewritten according to the table from `02-compilation.md§The draw F(...) case`:

| Source | Rewritten to |
|---|---|
| `draw F(p) { … }` | `draw: function F(p) { … }` |
| `native fn x = a.b` | `native: { fn: x = a.b }` |
| `native signal x = a.b` | `native: { signal: x = a.b }` |
| `on a.b (p) { … }` | `on: __on_a__b((p) => { … })` |
| `worker fn f() { … }` | `worker: { fn: function f() { … } }` |

After rewriting, the source is valid TypeScript. The Babel visitors recognise the rewritten shapes (a `LabeledStatement` whose label is `"draw"` whose body is a `FunctionDeclaration`, etc.) and lower them to runtime calls.

Three properties make the preprocessor more than a regex:

It pads. Every rewrite preserves byte offsets where possible by inserting padding spaces equal to consumed whitespace. When the rewrite is shorter than the original (no whitespace to consume), the padder falls back to comment padding (`/**/`). The goal is that source-map column offsets stay valid. On the `draw F` line specifically, a 1-character drift is unavoidable (the colon after `draw` is one character, which has no whitespace to compensate against), and this drift is accepted as the cost of the design.

It encodes kebab-case plugin names. `my-plugin.echo` is not a valid TS identifier (kebab-case isn't allowed in identifiers). The preprocessor encodes `-` as `_$M$_` so `my-plugin` becomes `my_$M$_plugin` in the rewritten identifier, which is a valid TS name. The visitor decodes the encoding when it reads the rewritten AST.

It synthesises identifiers for `on` blocks. The `on a.b (p) { ... }` rewrite produces `on: __on_a__b((p) => { ... })` — a synthetic call to a synthetic function name `__on_<plugin>__<event>`. The synthetic name is chosen so an accidental collision with user-written code is essentially impossible. The visitor then matches the synthetic callee pattern.

The preprocessor is around 100 LOC of regex + padding + identifier-encoding logic, plus another 200 LOC of edge-case handling (lines inside string literals that look like the pattern, lines inside comments that look like the pattern, multi-line `draw` declarations broken across newlines, conditional compilation directives). Calls to it during a typical 1 KLOC TSX file cost around 2–4 ms; not the bottleneck.

## Why the preprocessor exists at all

A reasonable question: why not extend the parser? Three real options, with the design's reasons for rejecting each:

**Option 1: require a custom Babel parser plugin.** Babel supports parser plugins via `@babel/parser`'s `plugins` option. We could add `dsl-keywords` to the parser-plugins list. Rejected because parser plugins are tightly coupled to Babel's internals (they're crates of code that hook into the lexer's token streams), they'd require us to maintain a parser plugin per AST host (Babel, SWC, Oxc, tsserver, biome — each has its own parser), and the parser plugins for less-popular features tend to bit-rot as the host parser evolves.

**Option 2: fork the parser.** Carbon ships its own `@carbon/parser` that's a fork of `@babel/parser` plus DSL keyword support. Rejected because forking a TypeScript parser is a multi-engineer commitment, and every TS spec evolution (new syntax features, decorator changes, satisfies operator, etc.) becomes a merge problem. Parser forks have a long history of starting bright and ending dark.

**Option 3: textual preprocessor.** What ships today. Rewrite the source so the standard parser accepts it. Pay the source-map drift cost. Pay the maintenance cost of the rewriter. Don't fork anything. Don't depend on parser plugins. The parser stays exactly what it would be without the DSL.

Option 3 is the cheapest design that delivers the keyword forms. The preprocessor is the localised cost of that choice. It is genuinely simple — 100 LOC of code, snapshot-tested, deterministic — but it is also the single piece of the build pipeline that operates on text rather than on an AST.

## What dropping the preprocessor requires

Killing the preprocessor means rewriting each of its five constructs in shapes that standard TypeScript already accepts. This is exactly the work that's covered in the per-construct CHOICE files in this folder:

- `native fn x = a.b` becomes `import { x } from "@plugins/a"`. See `native-fn-future.md` for the full discussion. The construct survives as typed imports driven by the type-generation pipeline.
- `native signal x = a::b` becomes `const x = nativeSignal<...>("a::b", initial)`. A plain typed call. The visitor checks the channel name against the manifest cache for diagnostics.
- `worker fn f() { ... }` becomes `const f = workerFn(function f() { ... })` or `/** @worker */ const f = (...) => { ... }`. See `worker-boundary-analysis.md` — the analysis is the value, the keyword is decoration.
- `on a.b (p) { ... }` becomes `onEvent("a.b", (p) => { ... })`. A plain typed call. The DSL collects the channel name for diagnostics.
- `draw F(...) { ... }` becomes either `function F(...) { return createDrawList(($) => { ... }) }` or remains a keyword form. See `draw-blocks-question.md` — the runtime survives in two of the three positions; the syntax is the contested part.

Each of these is its own decision in its own file. The preprocessor's fate is the cumulative result. If every per-construct file lands on a non-keyword shape, the preprocessor has nothing to do; we delete it and the build pipeline becomes fully AST-level. If even one per-construct file lands on a keyword shape, the preprocessor stays — at least for that one construct.

## Option A — keep the preprocessor

Ship the preprocessor as written. Accept the ±1-character source-map drift on rewritten lines. Maintain the regex, the padding logic, the kebab-case encoding, the synthetic-identifier scheme. Keep the build pipeline pinned to Babel's pre-parse hook for the life of the framework, or until someone re-implements the preprocessor in whatever substrate replaces Babel.

**What it buys:**

- The keyword forms ship. `draw F(...) { ... }` reads cleanly. `native fn x = a.b` is a one-line declaration. `worker fn f() { ... }` is the obvious shape. `on a.b (p) { ... }` saves the `onCleanup(listen(...))` wrapping. Each of these is more ergonomic to read than the standard-TS replacement.
- The framework's syntactic identity is preserved. "Carbon apps look like this" has a specific shape distinguishable from a Solid app or a React app at a glance. For the framework's marketing narrative, that's a real (if hard to measure) advantage.
- The preprocessor is small. 100 LOC of regex + padding. Not free, but not large. The maintenance cost is bounded.
- Snapshot tests are exhaustive. Every rewrite case has a fixture in `__fixtures__/preprocessor/`, the snapshot harness is written, the rewriter is deterministic. Bugs in the preprocessor are caught at PR time, not at user-build time.

**What it costs:**

- The preprocessor is the only piece of textual munging in the build. Every other pipeline stage operates on an AST: TS strip is AST, the DSL visitors are AST, Solid's preset is AST, Bun's bundler is AST. The preprocessor is the one exception. It is, as `02-compilation.md` puts it, "the only non-AST step in the pipeline."
- ±1-character source-map drift on rewritten lines is a permanent property of the design. For most users, this is invisible — the IDE's source-map consumer rounds to character boundaries — but for tools that work at sub-character precision (some code-coverage tools, some DOM-attachment-tracking tools, some breakpoint setters in unfamiliar IDEs), it can produce subtle wrong behaviour. The fix in those cases is "use the IDE Babel actively supports," which is not always available.
- Every regex has edge cases. The preprocessor has been hardened against the obvious ones (string literals containing the pattern, comments containing the pattern, multi-line declarations) but pattern-matching against source text can never be as principled as pattern-matching against an AST. New edge cases will appear over time as users write code shapes the original author didn't anticipate.
- Migrating off Babel becomes a multi-step project. If `05-build-pipeline/babel-future.md` lands on "port the DSL pass to SWC for speed" or "port to a Carbon-native Rust transform" (per `carbon-ideas/production/babel-and-modules/06-fast-babel-plugins.md`), the visitor port is straightforward — visitor patterns translate across AST hosts. The preprocessor port is a separate Rust-or-WASM project, because regex passes don't translate; the new substrate has to re-implement the rewriter from scratch in its own language.
- Documentation has to teach the preprocessor's rewrites. Every contributor encountering `draw F(...) { ... }` for the first time asks "is this real TypeScript?" The honest answer is "it parses as TypeScript after a regex rewrite that prepends a colon and the `function` keyword." That answer is technically correct and never satisfying.
- The preprocessor's behaviour is harder to debug than AST visitors'. When something goes wrong in a visitor, Babel's debug tooling — `path.toString()`, `path.node.loc`, the AST-explorer view — works. When something goes wrong in the preprocessor, the developer is comparing two strings and reasoning about regex.

**Comparables:**

- **Vue's `<script setup>` SFC compile.** Vue's SFC compiler does textual rewriting at the SFC level (the `<script setup>` block is preprocessed before being passed to the JS parser). It works because the SFC compiler is a separate tool, not a Babel hook, and the textual rewrites happen at a clear file-format boundary. Carbon's preprocessor is closer in spirit but works at a less-clean boundary (inside a `.tsx` file, mid-line).
- **Coffeescript, Livescript, etc.** Source-to-source compilers that produce JS from a different language. Closer in shape than Vue's SFC compiler but for a different purpose: they're full languages, not DSL keyword extensions. Carbon's preprocessor is the smallest possible version of the same idea.
- **Babel macros (`babel-plugin-macros`).** Source-level rewrites driven by tagged template literals or import shapes. They run as Babel visitors on AST nodes, not as preprocessors on source text. Carbon's preprocessor sits one level lower than Babel macros — closer to the parser than to the AST.
- **TypeScript itself does not have a preprocessor.** Every TS extension to the JS grammar (decorators, satisfies, JSDoc-style types) was added at the parser level by the TS team. They have a multi-engineer parser team to do that work. We don't.

**Effort to maintain:** small but permanent. ~100 LOC of preprocessor code stays in the repo. Snapshot fixtures grow with each new edge case. The cost is the cumulative debugging burden when users hit edge cases the original author didn't anticipate.

**Risk profile:** medium. The risk isn't that the preprocessor breaks dramatically — it won't. The risk is that it slowly accumulates complexity over years until it becomes someone's full-time-equivalent maintenance task, and removing it later becomes a major migration. Vue's SFC compiler is the cautionary example: started as a small textual rewrite, has accumulated into a several-engineer commitment.

## Option B — kill the preprocessor entirely

Drop the preprocessor. Reshape every keyword construct into a standard TS shape. Make the build pipeline fully AST-level.

This option is largely a *consequence* of decisions in other CHOICE files in this folder rather than a standalone decision. It can only land if every keyword form has an agreed standard-TS replacement:

- `native fn` → typed import (the recommended shape from `native-fn-future.md`'s Option B).
- `native signal` → `nativeSignal<...>(channel, initial)` typed call.
- `worker fn` → `workerFn(function f() { ... })` or `/** @worker */`-tagged arrow function (per `worker-boundary-analysis.md`'s Option B shape).
- `on` → `onEvent("plugin.event", handler)` typed call.
- `draw` → `createDrawList(($) => { ... })` runtime API (per `draw-blocks-question.md`'s Position B), or removed entirely (Position C).

If even one of those decisions lands on "keep the keyword form," the preprocessor has to stay for that construct. Killing the preprocessor is the all-or-nothing choice; it's not a per-construct gradient.

**What it buys:**

- The build pipeline becomes fully AST-level. Every recognition is a real AST shape match: `Decorator { expression: CallExpression { callee: Identifier("needs") } }`, `CallExpression { callee: Identifier("asset"), args: [StringLiteral] }`, `VariableDeclaration { kind: "using" }`, etc. The standard parser is sufficient. No pre-parse hook is needed.
- The SWC/Oxc port path is unblocked. Babel-visitor patterns translate to SWC's `VisitMut` patterns straightforwardly when both sides agree on AST shape. Without the preprocessor, the only port work is rewriting the visitor logic; with the preprocessor, the additional work is reimplementing the rewriter in the new substrate's language. Carbon-native Rust transform per `06-fast-babel-plugins.md` becomes feasible.
- Source-map drift goes to zero. Every node's `loc` is whatever Babel's parser produced; no rewriter has shifted columns.
- Documentation simplifies. "Carbon apps are TypeScript apps with a few visitors that recognise specific patterns." No "actually it's TypeScript-after-a-regex-rewrite" footnote.
- Edge cases shrink. AST shape matching has well-defined semantics: either the shape matches or it doesn't. No regex ambiguity, no "what if a user writes this kind of comment" surprises.
- New contributors learn standard TS plus a small set of visitor patterns. Stencil-shaped onboarding rather than Vue-shaped.

**What it costs:**

- The keyword forms are gone. Every per-construct CHOICE file has to land on the standard-TS shape. That's already the recommended position in each file (per the triage and per the maintenance-asymmetry argument), but it's a real change from the spec's keyword-form design.
- Reading the source is slightly less direct in places. `import { ping } from "@plugins/my-plugin"` is one extra layer of indirection compared to `native fn ping = my-plugin.ping`. `workerFn(function f() { ... })` is two extra characters per declaration over `worker fn f() { ... }`. Each of these is small individually; they accumulate to a slightly less syntactically-distinct framework.
- The framework loses its most-distinctive surface. With the keyword forms gone, carbon-native looks like Solid + plugins + capability codegen + tiny-skia. Those are still real differentiators, but the "and a DSL with custom syntax" line is gone. For some marketing audiences, this is a real loss; for others, a relief.
- The reference implementation in `carbon-ideas/DSL/babel-plugin/src/preprocessor.ts` is archived. The 100 LOC isn't wasted (it informed the design and serves as the spec for what the keyword forms would have looked like) but it doesn't ship.

**Comparables:**

- **Stencil.** TC39 decorators on plain TS. No preprocessor. Stable shape over years. Roughly the surface Option B targets across the whole DSL.
- **React Compiler.** Memoisation pass on standard React code. No preprocessor. Reads `'use memo'` directive comments but doesn't accept new keyword forms. The shape Meta could afford to ship (and chose not) a grammar fork; they shipped analyses on standard syntax instead.
- **Solid's `babel-preset-solid`.** Pure JSX transform. Reads JSX (which Babel's parser already accepts). No preprocessor. Trivially portable across AST hosts.
- **`babel-plugin-react`.** No new shapes; just JSX-to-`React.createElement` lowering. Same shape as preset-solid. Trivially portable.

The pattern across all of these: stable, portable surfaces are visitors on standard syntax. Grammar forks are the exception, not the norm, and the projects that ship grammar forks pay for them in long-term compiler-team commitments.

**Effort:** the marginal cost of dropping the preprocessor itself is small — delete the file, remove the `parserOverride` hook from the plugin's `pre`. The real cost is the per-construct work covered in the other CHOICE files. If those land on standard-TS shapes anyway, killing the preprocessor is free; if they don't, it's blocked.

**Risk profile:** low. We lose syntactic distinctiveness; we keep all the load-bearing analyses (`@needs` collection, `asset()` resolution, worker boundary check, type-generation-driven plugin imports). The framework's perf, security, and DX properties are unchanged. Only the source-code shape changes.

## How they compare on the dimensions that matter

| Dimension | A: keep preprocessor | B: kill preprocessor |
|---|---|---|
| Lines of preprocessor code | ~100 + edge cases | 0 |
| Build pipeline shape | one textual + AST passes | fully AST |
| Source-map drift | ±1 char on rewritten lines | none |
| SWC/Oxc port path for DSL | requires re-implementing rewriter | straightforward (visitors port) |
| Carbon-native Rust transform path | requires preprocessor port | unblocked |
| Keyword forms | available | unavailable |
| Per-construct decisions independent | no — preprocessor tied to keyword forms | yes — each construct on its own merits |
| Snapshot test surface | preprocessor fixtures + visitor fixtures | visitor fixtures only |
| Edge-case surface | regex-driven, growing | AST-driven, bounded |
| Contributor onboarding | "keyword forms + preprocessor trick" | "visitors on standard TS" |
| Identity differentiator | "carbon has its own syntax" | "carbon has its own analyses" |
| Reversibility | hard to remove preprocessor once shipped widely | easy to add a preprocessor later if real demand emerges |

## What the question really is

Stripping away the noise: **does carbon-native ship a textual preprocessor as a permanent piece of its build pipeline, or does the DSL fit entirely inside the standard TS AST?**

If the answer is "yes, the syntactic gain is worth the cost": Option A. We pay the maintenance bill, we lock the build to Babel's pre-parse hook for the foreseeable future, we ship `draw F(...) { ... }` and `native fn x = a.b` as recognisable shapes.

If the answer is "no, the analyses are the value and the syntax doesn't earn its weight": Option B. We drop the keyword forms (in coordination with the per-construct CHOICE files), we drop the preprocessor, we get a fully AST-level pipeline that's portable to any future substrate.

The two options are largely tied to the per-construct decisions in `native-fn-future.md`, `draw-blocks-question.md`, and `worker-boundary-analysis.md`. If those resolve in favour of standard-TS shapes (the Option B recommendation in each), this file resolves in favour of dropping the preprocessor automatically. If any of them resolves in favour of the keyword form, the preprocessor stays for that construct.

## Interaction with `05-build-pipeline/babel-future.md`

A specific cross-reference worth pulling out. `babel-future.md` is the load-bearing CHOICE in the build-pipeline epic — what does Babel do, or not do, in the carbon-native pipeline? Three of its four options (drop Babel entirely, port the DSL to SWC, port to a Carbon-native Rust transform) are *blocked* by Option A here. The preprocessor's existence forces Babel to stay on the critical path because Babel's `parserOverride` hook is what runs the preprocessor.

Concretely: under Option A here, `babel-future.md` can only land on "stay on Babel for the DSL pass; let Bun handle TS strip and JSX" — its Option B (the recommended one, currently). Its Options C and D (port to SWC, port to Rust) require the preprocessor to be re-implemented in the new substrate as a separate project. Under Option B here, all four of `babel-future.md`'s options are open; the DSL pass becomes portable.

This is the strongest single reason to drop the preprocessor: it preserves optionality for the build-pipeline epic. Keeping it ties the build pipeline to Babel forever, or until someone does the rewriter-port work.

## Comparables, named explicitly

A few specific projects shipped versions of this trade-off and provide useful precedent.

**Babel preset-solid.** Pure visitor pass on standard JSX. No preprocessor. Solid's compiler team is small (1–2 people active at a time) and the preset has been stable for years. Roughly the shape carbon-native would have under Option B.

**Vue's `<script setup>` SFC compile.** Closest comparable to Option A. Compile-time pass that adds new accepted shapes the parser doesn't natively handle, inside an SFC compiler. Vue ships this with a multi-engineer compiler team. The pass has grown materially over its lifetime — top-level `await`, `defineProps` macro, `defineEmits` macro, `defineExpose` macro, `defineSlots` macro, `defineModel` macro. Each addition is a compiler-team commitment.

**Stencil's decorator pass.** Component DSL via TC39 decorators (`@Component`, `@Prop`, `@Watch`, `@Listen`, `@State`). No preprocessor. No new keyword forms. Has been stable in shape for years. Closer to Option B than Option A. Maintenance burden is bug fixes plus the occasional new decorator.

**MobX decorators.** Pre-Stage-3-decorator-era MobX shipped a `babel-plugin-mobx` that recognised legacy decorator syntax. When TC39 decorators changed shape (Stage 3 spec evolved away from the legacy form), MobX had to support both flavours simultaneously for years. The lesson: tying a framework to a non-standard syntax means tracking the standard's evolution, which is a separate engineering bill.

**React Compiler.** Memoisation pass on standard React code. No preprocessor. Reads `'use memo'` directives but doesn't accept new keywords. Meta — which has the largest possible compiler team — chose explicitly not to ship a grammar fork for React. That's a strong precedent.

The pattern across these: **stable, long-lived surfaces ship as visitors on standard syntax. Grammar-augmenting compilers are the exception, and they're shipped by teams that can afford a permanent compiler commitment.** Carbon-native is not such a team.

## My recommendation if you want one

You said don't pre-decide, so I won't. But I'll flag where I'd lean: Option B (kill the preprocessor), conditional on the per-construct CHOICE files landing on the standard-TS shapes recommended in each. If `native-fn-future.md` lands on typed imports, `draw-blocks-question.md` lands on `createDrawList`, `worker-boundary-analysis.md`'s Option B shape, and `on` becomes `onEvent(...)`, the preprocessor has nothing left to recognise and we delete it.

If any per-construct file lands on a keyword form, the preprocessor stays for that construct, and Option A is the answer here. The maintenance asymmetry argument (per `keep-subset-or-kill.md`) says that's the worst-of-both-worlds shape — paying the preprocessor cost permanently for a single construct's nicer syntax — but if that's the construct that genuinely earns its weight, the cost is defensible.

Option A is what you'd pick if the keyword forms are themselves part of the framework's identity and the preprocessor is the price of that identity. Defensible; the framework is shipping an identity worth paying for.

Option B is what you'd pick if the analyses are the value and the syntax is decoration. Defensible; matches the maintenance shape of every comparable project that's been stable for years.

But the trade-offs are real and the choice cascades from the per-construct files. When you've decided each of those, this one is largely settled. When you've decided this one, tell me, and I'll write the consequences across the per-construct files (where any "keep keyword form" position has to be flagged as "blocked by preprocessor decision") and into `05-build-pipeline/babel-future.md` (where the DSL-pass portability question is unlocked).

## Open sub-questions

1. **If Option A, how do we keep the preprocessor's edge-case suite from rotting?** New TS syntax features (satisfies, decorator shape changes, accessor in classes, new pragma forms) can interact with the regex in ways the current suite doesn't cover. Default: extend the snapshot fixture set with each new TS minor; treat preprocessor regressions as P0 bugs.
2. **If Option A, do we ship a preprocessor port in Rust as part of the v2 Carbon-native transform (per `06-fast-babel-plugins.md`)?** Yes if the v2 transform ships; the Rust port is feasible (regex + padding logic + identifier encoding), just additional work. Estimate 1–2 dev-weeks for the port.
3. **If Option B, what happens to `carbon-ideas/DSL/babel-plugin/src/preprocessor.ts`?** Archived as reference material in `carbon-ideas/_archive/`. The code informed the design and serves as the canonical record of what the keyword forms would have looked like; it doesn't ship.
4. **If Option B, do we ever revisit?** Probably not. The maintenance asymmetry argument says adding a preprocessor later is also not free — it's the same engineering commitment whenever it happens. If real users ask for keyword forms in v2, the right answer is to add them as syntax sugar inside an SFC-style file format, not to add a regex preprocessor mid-file.
5. **What's the migration story for any user who's hand-rolled DSL keyword usage in early-access code?** Today no shipping app uses the keyword forms (the DSL exists as spec, not feature, per `README.md`'s status snapshot). If the keyword forms are dropped before anyone ships them, the migration is "don't write them in the first place." If they're dropped after a release that includes them, `carbon dsl migrate <from>-<to>` is the codemod runner.

These can wait until the per-construct decisions are settled, since they cascade into this one.

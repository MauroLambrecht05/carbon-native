# Choice: keep all eight, subset to five, or kill the DSL entirely?

This is the load-bearing decision in this epic. The question is not "which DSL features are good"; it's "what is the right shape for a 2026 framework's compile-time pass on top of TypeScript, given that the framework is small, the team is small, and nobody has used it yet." Every other choice in this folder is downstream of how this one resolves.

This document lays out the three real options, what each one buys, what each one costs, what comparable projects have done, and the question for you to decide. **It does not pre-decide.** When you've chosen, tell me which option, and I'll write the consequences into the affected files in this epic and the epics it touches.

## The three options at a glance

**Option A — Keep all eight.** Ship `@needs`, `asset()`, `using`, `native fn`, `native signal`, `worker fn`, `on`, `draw` exactly as `carbon-ideas/DSL/` specifies. Maintain the textual preprocessor. Maintain the Babel-visitor pass for each construct. Document each. Write codemods for each major version bump. Permanent eng cost; maximum syntactic leverage.

**Option B — Subset to five.** Keep `@needs` (TC39 decorator), `asset()` (standard call), `using` (TC39 standard, no transform), the worker free-variable analysis (now run on JSDoc-tagged or `workerFn`-wrapped functions), and the type generation that backs typed plugin imports. Drop the textual preprocessor entirely. Drop `native fn`/`native signal`/`worker fn`/`on`/`draw` as keyword forms — replace them with idiomatic TypeScript shapes (typed imports, decorators, function calls). Net: the DSL becomes a set of *analyses on standard TS*, not a grammar.

**Option C — Kill it entirely.** Configure the build as `@babel/preset-typescript` + `babel-preset-solid` + Bun.build, with no DSL plugin in the chain. Make capabilities a TOML manifest the developer hand-writes (the Tauri v2 shape). Make plugin commands plain typed imports from generated `.d.ts` files. Make assets a runtime helper (`asset(url)`) without compile-time resolution. Drop the worker boundary check, drop `draw` blocks, drop everything. Lowest-maintenance; loses Bet 4 from `00-the-frame/the-five-load-bearing-bets.md`.

## What "the eight constructs" buy and cost individually

Before evaluating the three packages, get clear on which constructs are doing what work. Each row below is "what would we lose if this one construct went away."

| Construct | What it buys | Cost to ship | Cost to maintain |
|---|---|---|---|
| `@needs(...)` | Capability strings collected at build → manifest the host enforces. The differentiator vs Tauri's hand-written `capabilities/*.json`. | TC39 decorator, no preprocessor needed. ~150 LOC visitor + collector. | Low. Standard TS. |
| `asset("./x.png")` | Compile-time existence check, content-addressed bundle entry, dedup, missing-asset = compile error. | Standard call shape. ~250 LOC visitor + asset graph + MIME sniffer. | Low. Standard TS. |
| `using fh = ...` | TC39 explicit resource management. Cleanup of native handles can't be forgotten. | Native Babel support. The DSL's only contribution is `[Symbol.dispose]` on generated types. | Trivial. |
| `native fn x = a.b` | Typed wrapper for plugin commands; argument and return types from generated `.d.ts`; error if command doesn't exist. | Requires the textual preprocessor (because `native fn` isn't standard TS). ~350 LOC visitor. | High — preprocessor is the single hardest thing in the whole pipeline. |
| `native signal x = a::b` | Reactive bridge to a plugin event channel; auto cleanup; type-derived initial value. | Same preprocessor cost as above. ~300 LOC visitor. | High — same reason. |
| `worker fn f() { ... }` | Free-variable analysis catches "captured a UI signal in worker code" at build time; module split into UI proxy + engine registration. | Preprocessor for the keyword. The free-variable scan is the substantive work and runs on whatever shape it's wrapped in. ~600 LOC. | Medium — analysis is novel; keyword form is preprocessor cost. |
| `on a.b (p) { ... }` | Saves writing `onCleanup(listen("a::b", (p) => ...))` by hand. Event-name checked at build time. | Preprocessor cost. ~250 LOC visitor. | Medium — saves one line per call site, not a strong argument. |
| `draw F() { ... }` | Op-list lowering for high-density paint workloads (sparklines, charts, custom widgets). Banned constructs (JSX, await, signal reads) caught at build time. | Preprocessor cost. ~700 LOC visitor + op-list runtime. | High — closed vocabulary requires DSL evolution every time the renderer adds a primitive. |

Three things stand out. First, `@needs`, `asset()`, and `using` are cheap because they ride on syntax TypeScript already accepts. Second, `native fn`, `native signal`, `worker fn`, and `on` all share a single source of pain: the textual preprocessor (`carbon-ideas/DSL/babel-plugin/src/preprocessor.ts`). Removing the preprocessor removes most of the maintenance burden, but it also forces a redesign of those four constructs. Third, `draw` is the one construct whose value is *paint-specific* and whose closed vocabulary is genuinely useful — and also the one whose runtime can ship as a plain API without the syntax.

## Option A — Keep all eight

This is the "ship the spec as written" choice. `carbon-ideas/DSL/` describes the full design; the reference implementation in `babel-plugin/src/` is mostly real. Closing the gap is shipping work, not design work.

**What it buys:**

- The fullest expression of the carbon-native developer experience. App authors write `native fn echo = my-plugin.echo;` and get a typed, validated, capability-collecting wrapper for free. They write `draw Sparkline(props) { rect(...); path(...); }` and get a flat op-list for free. The framework's pitch is "writing apps in carbon-native is genuinely nicer than writing them in Tauri or Electron," and the DSL is most of why.
- Maximum syntactic leverage for capability collection. `@needs` collects from decorators *and* from `native fn` references *and* from `on` references *and* from plugin manifests' transitive declarations. The capability set is genuinely automatic, not partly automatic.
- The `draw` block's closed vocabulary is enforced at compile time. JSX inside paint, `await` inside paint, signal reads inside paint — all rejected before the user can ship them. Hard for a runtime API to give you the same enforcement.
- The DSL becomes a recognisable identity for the framework. "Carbon apps" become "apps written in this set of shapes," the way Solid apps are recognisable by `createSignal` or React apps are recognisable by JSX.

**What it costs:**

- The textual preprocessor stays. It is, as `02-compilation.md` says, "the only piece of textual munging in the pipeline." Every change to it has to manually preserve column offsets, reason about regex ambiguity, and worry about edge cases (multi-line `draw` declarations, comments that look like the preprocessor's pattern, conditional compilation). The 1-character source-map drift on `draw F` lines is a permanent property of the design.
- Migrating the build pipeline from Babel to SWC or Oxc requires re-implementing the preprocessor in Rust or a different JS substrate. SWC's plugin model accepts WASM-compiled visitors; the preprocessor's regex pass would need to be re-expressed as either a parser plugin or a separate textual pass run before the bundler. This locks the DSL to Babel until someone does that work.
- Eight constructs, each with their own visitor, their own diagnostics, their own snapshot fixtures, their own runtime entry point. This is the largest possible surface area for the smallest team to maintain.
- Contributor onboarding tax. A new contributor to carbon-native has to learn JSX (which they probably know), TypeScript (which they probably know), Solid's reactive model (which they might know), tiny-skia's paint model (which they don't know), the plugin C-ABI (which they don't know), *and* eight new shapes that don't appear in any other project. That last one is the cost we control and choose to pay or not pay.
- Documentation tax. Every construct needs a tutorial, a reference page, a migration guide between major versions, examples, and "why this and not the obvious alternative" rationale. `carbon-ideas/DSL/docs/` is ten files for this reason.
- Codemod tax at every major bump. `carbon dsl migrate <from>-<to>` is specified as the migration mechanism; each major needs a codemod for every changed construct. Eight constructs means up to eight codemods per major.
- The maintenance asymmetry is the killer here. Vue's `<script setup>` is a small surface that grew into several engineer-years of compiler work because the surface keeps adding shapes (top-level `await`, defineProps macro, defineEmits macro, defineExpose macro, defineSlots macro, etc.). Once you're in "we ship a grammar," the grammar's evolution is yours.

**Comparables:**

- **Vue's `<script setup>`.** Closest comparable: a compile-time pass that adds new accepted shapes the parser doesn't natively handle. Vue ships this inside an SFC compiler, not as a Babel pass on plain `.ts`. The pass's surface has grown materially over its lifetime. Vue can afford this because Vue has a multi-engineer compiler team. We don't.
- **Stencil's decorator pass.** Component DSL via TC39 decorators (`@Component`, `@Prop`, `@Watch`, `@Listen`, `@State`). No preprocessor. No new keyword forms. Has been stable in shape for years. Closer in spirit to Option B than Option A.
- **Solid's `babel-preset-solid`.** Pure JSX transform. Does not add new keyword forms. Does not add `native fn` or `draw` shapes. Does add automatic-tracking analysis for JSX expression containers. Closer to a focused JSX compiler than a general DSL.
- **React Compiler.** Memoisation pass on standard React code. Does not add new shapes. Reads `'use memo'` directives but doesn't accept new keywords. The shape Meta could afford — and chose not — to pay the grammar-fork cost.
- **`babel-plugin-react`.** No new shapes; just JSX-to-`React.createElement` lowering. Trivially portable to SWC, Oxc, or any other AST-shape-compatible host.

The asymmetry is consistent: the projects that ship a grammar pay for it forever; the projects that ship analyses on standard syntax pay almost nothing.

**Effort to ship Option A from current state:** large. Wiring up all eight visitors into the active build, writing the diagnostic snapshot tests, writing the `carbon dsl migrate` codemod runner, writing the documentation, writing the `__fixtures__` corpus, integrating with the type-generation pipeline (`03-plugin-system/type-generation.md`), integrating with `04-security-and-capabilities/capability-codegen.md`. Estimate 8–12 person-weeks for the build-out, plus 4–6 weeks of polish and docs.

**Risk profile:** medium-high. The risk is that two or three of the eight constructs turn out to be ornamental — used in the kitchen demo and nowhere else — and we keep maintaining them anyway because they're shipped.

## Option B — Subset to five (recommended)

This is what Agent E's triage and Agent D's build-pipeline analysis independently converged on. The shape of the subset:

**Keep:**
- `@needs(...)` — TC39 decorator. The capability collector. The most load-bearing single construct in the DSL because it's the connection point between code and the capability lockfile that distinguishes carbon-native from Tauri.
- `asset("./x.png")` — standard call shape. The visitor recognises a function name `asset` whose only arg is a string literal, resolves the path, hashes the contents, and rewrites the call. No preprocessor needed; the shape is already valid TS.
- `using fh = ...` — TC39 standard. Babel's `@babel/plugin-proposal-explicit-resource-management` handles it. The DSL's contribution is just inserting `[Symbol.dispose]` into generated `.d.ts` for native handles.
- The free-variable analysis that backs `worker fn` — but run on `workerFn(function() { ... })` calls or `/** @worker */`-tagged arrow functions. The substantive analysis (catching captured UI signals) survives; the keyword form does not.
- The type-generation pipeline (`carbon plugin sync` → `.carbon/types/plugins/<name>.d.ts`) that backs typed plugin imports. The imports themselves are plain `import { echo } from "@plugins/my-plugin"`, with types coming from the generated `.d.ts`.

**Drop:**
- The textual preprocessor entirely. No more regex pass before `@babel/parser`. No more 1-character source-map drift. No more "ambiguous label rewrite" diagnostic.
- `native fn x = a.b;` keyword form. Replace with typed `import { x } from "@plugins/a"` driven by the type generator. The capability-implication ("using `echo` from `my-plugin` implies `plugin:my-plugin`") moves to a Babel visitor that walks `import` statements and contributes to the same `BuildContext.permissions` collector that `@needs` writes to.
- `native signal x = a::b;` keyword form. Replace with `const x = nativeSignal<Events["cpu_usage"]>("sysinfo::cpu_usage", 0)` — a plain typed call. The DSL visitor checks the channel string against the manifest cache for diagnostics; that's the one job that survives.
- `worker fn f() { ... }` keyword form. Replace with `const f = workerFn(function f() { ... })` or `/** @worker */ const f = (...) => { ... }`. The free-variable analysis runs on the wrapped function body. Module-splitting into `Foo.workers.ts` still happens at build time, driven by the visitor that recognises the `workerFn` call.
- `on a.b (p) { ... }` keyword form. Replace with `onEvent("a.b", (p) => { ... })` — a plain typed call. Saves one line of `onCleanup` boilerplate vs the explicit form. Not a strong argument for new syntax.
- `draw F() { ... }` keyword form — *contested*. See `draw-blocks-question.md` for the full discussion. The subset position here is "drop the keyword form, keep the runtime op-list as a plain API (`createDrawList(($) => { ... })`)." The compile-time JSX/await/signal-read rejection becomes a lint rule rather than a visitor rejection. This is the loosest part of the subset; it could go either way.

**What it buys:**

- The capability-codegen story survives intact. `@needs` is the highest-leverage construct in the whole DSL, and it ships in Option B as cleanly as in Option A.
- The asset pipeline survives intact. `asset()` is a standard call; the visitor doesn't need the preprocessor.
- The worker boundary check — the actual interesting analysis — survives. The keyword form goes away, but the analysis is the value, not the syntax.
- The build pipeline becomes fully AST-level. The SWC/Oxc port path is unblocked. If we ever decide Babel's perf is a problem (`05-build-pipeline/babel-future.md`), porting the visitors is feasible. With Option A, porting the preprocessor is a separate Rust-or-WASM project.
- The contributor onboarding tax drops. A new contributor learns standard TypeScript shapes plus three Babel visitors. That's a Stencil-shaped surface, not a Vue-shaped one.
- The eight-construct grammar collapses to "standard TS, with three visitors that recognise specific patterns." This is straightforward to document, easy to evolve, and bounded in scope.
- We keep the option to add keyword forms later if real users genuinely demand them. Removing constructs after they're shipped is hard. Adding constructs after we know they're needed is easy.

**What it costs:**

- The keyword forms are nicer to read. `native fn echo = my-plugin.echo;` reads better than `import { echo } from "@plugins/my-plugin"`. `draw F(props) { rect(...) }` reads better than `function F(props) { return createDrawList(($) => $.rect(...)) }`. The subset trades readability for maintainability.
- The "carbon-native has its own DSL" identity dilutes. The framework's pitch becomes "Solid + tiny-skia + plugins + capability codegen" instead of "Solid + tiny-skia + plugins + capability codegen + a DSL." The DSL was never the central pitch, but losing it is a marketing-narrative cost.
- A few constructs lose compile-time guarantees. `draw` blocks today reject JSX inside paint at build time; the subset version (a runtime op-list API) catches the same problem at runtime or via lint, both of which are weaker than a compile error.
- We lose the work that's already gone into the reference implementation of the dropped visitors (`native-fn.ts`, `native-signal.ts`, `worker-fn.ts`, `on-block.ts`, `draw-block.ts`, `preprocessor.ts`). That work isn't wasted in the sense that it informed the design, but it's wasted in the sense that the code doesn't ship.

**Comparables:**

- **Stencil.** Decorator-based component DSL on plain TS. No preprocessor. Stable shape over years. Roughly the surface Option B targets.
- **`babel-plugin-react-compiler` / React Compiler.** Pure analysis on standard React code. No new shapes. Same shape as the worker-boundary-analysis-as-visitor approach in Option B.
- **Apollo's GraphQL codegen + typed-document-node pattern.** Plugin commands could follow the same shape: `plugin.toml` → generated `.d.ts` → typed imports. Same idea: codegen replaces grammar.
- **TC39 decorators (Stage 3).** Standard, IDE-supported, increasingly portable. `@needs` riding on this is the cleanest possible decision.

The pattern across these comparables: **stable surfaces ship as Babel/Babel-equivalent visitors on standard syntax. Unstable or growing surfaces ship as parser-augmenting compilers.** Option B puts carbon-native in the first category.

**Effort to ship Option B from current state:** medium. Wiring up the three load-bearing visitors (`@needs`, `asset()`, worker analysis), writing the type-generation pipeline that replaces `native fn` (which is mostly `03-plugin-system/type-generation.md` work), writing migration notes for the dropped constructs (which nobody is using yet, so the migration is "don't write these in the first place"). Estimate 4–6 person-weeks for the active subset, with the type-generation work counted in `03-plugin-system/`.

**Risk profile:** low. We're shipping a smaller surface that's easier to expand than to contract. If a year in we discover users genuinely want `draw F() { }` keyword form back, adding it to a subset is a minor version. If we ship Option A and discover three of the eight constructs are dead weight, removing them is a major version.

## Option C — Kill it entirely

The skeptic's choice. The argument: capability declaration is a TOML manifest the developer hand-writes (the Tauri v2 shape, which works fine in practice). Plugin commands are plain typed imports from generated `.d.ts` files. Assets are a runtime helper (`asset(url)`) that resolves at runtime against the bundle's asset table. The worker boundary check becomes a lint rule, not a build-time error. Draw blocks become a runtime API. Don't ship a Babel plugin at all; configure Babel as `@babel/preset-typescript` + `babel-preset-solid` and stop.

**What it buys:**

- The build pipeline collapses. No DSL plugin to maintain. No diagnostic system to maintain. No snapshot fixtures, no codemod runner, no `carbon dsl migrate` command, no documentation pages dedicated to DSL constructs. The CLI's `dev` and `build` paths are simpler. The build cache key (per `05-build-pipeline/build-cache.md`) is simpler — one fewer plugin version to mix into the BLAKE3 hash.
- Onboarding becomes "you know TypeScript and Solid; you know how to write a carbon app." There is nothing carbon-specific about the syntax. The framework's identity moves entirely to the runtime layer.
- The framework can be marketed as "a tiny native runtime for Solid apps" without any caveats about a DSL. Some developers find DSLs off-putting; this answer welcomes them.
- Porting the build pipeline to SWC/Oxc/anything else has zero DSL constraints, because there's no DSL to port.

**What it costs:**

- We lose Bet 4 from `00-the-frame/the-five-load-bearing-bets.md`. The bet was that capability collection as a *derived* artifact (from `@needs` annotations, automatic, code-checked) is the differentiator vs Tauri's hand-written manifest. Killing the DSL means killing that automaticity. Capability declaration becomes hand-writing TOML and forgetting to update it, which is exactly the problem the bet was supposed to solve.
- We lose the worker boundary check entirely. Today even Option B catches "captured a UI signal in worker code" at build time. Option C catches it at runtime, which is much later, much more expensive, and much more confusing for the developer.
- We lose compile-time asset validation. `asset("./logo.png")` becomes "throw at runtime if the file isn't in the bundle." Typos in asset paths become runtime errors instead of build errors. The DX regression here is real.
- We lose the framework's most-distinguishing developer-experience features at the same moment we're trying to land them.
- The marketing pitch becomes harder. "carbon-native is a tiny native runtime for Solid apps" is true, but it's not different enough from Tauri (which is a bigger native runtime for browser apps) to justify a switch. The DSL was the third differentiator after kernel size and capability codegen; without it, we lean entirely on the first two.
- We pay essentially no maintenance cost for the visitors that are already cheap (`@needs`, `asset`, `using`). The DSL's worst-cost constructs are the ones the textual preprocessor enables; the cheapest ones are nearly free. Killing all of them to escape the maintenance of three is over-correction.

**Comparables:**

- **Tauri v1 and v2.** Capabilities-as-data: hand-written `capabilities/*.json`. Works. Has shipped real apps. Has a known UX cost: developers forget to update it when the code changes, and the drift is caught only at runtime.
- **Electron.** No DSL. No capability system. App author writes whatever they want. Closest answer to "kill it entirely," and the security record reflects that.
- **Solid + Vite app with no carbon-specific tooling.** What Option C effectively makes carbon-native into. The developer writes a Solid app and the build pipeline is roughly the Vite shape.

The Tauri comparable is the most informative. Tauri's hand-written capability manifest is a known UX wart that the Tauri team would fix if they could redesign from scratch. Carbon-native has the chance to fix it from the start. Option C says no.

**Effort to ship Option C from current state:** small. Remove the Babel plugin from the build chain. Document the runtime helpers (`asset(url)`, `createDrawList(...)`) that replace the visitors. Write a TOML schema for hand-written capability manifests. Estimate 2–3 person-weeks.

**Risk profile:** medium. Low immediate risk — the build pipeline gets simpler and we ship faster. High strategic risk — we ship a framework that looks indistinguishable from "Solid on a smaller Tauri" and we have to differentiate on something else.

## Maintenance asymmetry, named explicitly

A point worth pulling out because it shows up in every decision in this folder.

A grammar fork is a permanent eng cost. Once you ship `draw F() { }` as accepted syntax, you ship the parser support, the diagnostic codes, the source-map handling, the IDE integration, the codemod migrations, the documentation, and the contributor education forever. Every future change to the construct touches all of those. Every port to a new build substrate (SWC, Oxc, Rspack, the next thing) re-implements the parser support. Vue's `<script setup>` started as four shapes; it's currently around twelve, and each addition is a compiler-team commitment.

A Babel-visitor analysis on standard TypeScript is cheap. The visitor matches AST shapes the parser already accepts. The IDE already understands the syntax. The diagnostics ride on Babel's existing code-frame helper. Porting to a new substrate translates the visitor logic, which is straightforward when the substrate has a similar AST. Stencil's decorators have been stable in shape for years; the maintenance bill is bug fixes and the occasional new decorator.

This asymmetry is why Option B is the recommended answer if we want one. Option B does Stencil-shaped work; Options A and C do other things.

## Contributor onboarding tax — the part that's hardest to measure

Imagine a developer who has shipped a Solid app, knows TypeScript well, and has heard that carbon-native is a small native runtime. They `carbon create my-app` and start reading the kitchen-sink demo.

Under Option A, they encounter:

```tsx
@needs("fs:read:./assets")
native fn echo = my-plugin.echo;
native signal cpu = sysinfo::cpu_usage;

worker fn render(samples: Float32Array): Float32Array {
  return fft(samples);
}

draw Sparkline({ data, w, h }) {
  rect(0, 0, w, h, { fill: "#1a1a1f" });
  path((p) => { /* ... */ }, { stroke: "#7c5cff" });
}

on my-plugin.ready (p) {
  console.log("plugin v", p.version);
}
```

Five new shapes the developer has never seen. Each one needs a doc page to explain. Each one is "carbon-specific" in a way that doesn't transfer to other projects.

Under Option B, they encounter:

```tsx
@needs("fs:read:./assets")
import { echo } from "@plugins/my-plugin";

const cpu = nativeSignal<number>("sysinfo::cpu_usage", 0);

const render = workerFn(function render(samples: Float32Array): Float32Array {
  return fft(samples);
});

function Sparkline({ data, w, h }: SparklineProps) {
  return createDrawList(($) => {
    $.rect(0, 0, w, h, { fill: "#1a1a1f" });
    $.path((p) => { /* ... */ }, { stroke: "#7c5cff" });
  });
}

onEvent("my-plugin.ready", (p) => {
  console.log("plugin v", p.version);
});
```

One new decorator (`@needs`), four ordinary function calls (`nativeSignal`, `workerFn`, `createDrawList`, `onEvent`), and standard TypeScript imports. The developer has seen all these patterns before in other libraries.

Under Option C, they encounter:

```tsx
import { echo } from "@plugins/my-plugin";

const cpu = nativeSignal<number>("sysinfo::cpu_usage", 0);

const render = (samples: Float32Array): Float32Array => fft(samples);

function Sparkline({ data, w, h }: SparklineProps) {
  return createDrawList(($) => {
    $.rect(0, 0, w, h, { fill: "#1a1a1f" });
    $.path((p) => { /* ... */ }, { stroke: "#7c5cff" });
  });
}

onEvent("my-plugin.ready", (p) => {
  console.log("plugin v", p.version);
});

// And in carbon.toml:
//   [capabilities]
//   permissions = ["fs:read:./assets", "plugin:my-plugin", ...]
```

Looks similar to Option B, but the capability declaration has moved out of the source file and into a TOML manifest the developer has to remember to update when they add new code. The worker boundary check is now a runtime cost rather than a build-time guarantee.

The tax difference between A and B is substantial. The tax difference between B and C is smaller but the *lost capability* is large. Option B is where the cost-benefit trade flattens.

## Comparison table

| Dimension | A: keep all eight | B: subset to five (recommended) | C: kill entirely |
|---|---|---|---|
| Effort from current state | 8–12 weeks build-out + 4–6 polish | 4–6 weeks active visitor work | 2–3 weeks of teardown |
| Textual preprocessor | yes, permanent | no | n/a |
| Capability codegen | yes, fully automatic | yes, fully automatic | no (hand-written manifest) |
| Worker boundary check | build-time | build-time | runtime/lint only |
| Asset compile-time validation | yes | yes | runtime only |
| `draw` op-list compile-time guards | build-time | runtime/lint | runtime only |
| New keyword forms | five (`native fn`/`signal`, `worker fn`, `on`, `draw`) | none | none |
| SWC/Oxc port path | blocked until preprocessor is ported | unblocked | unblocked |
| Contributor onboarding | five new shapes | three visitor patterns on standard TS | nothing carbon-specific |
| Marketing narrative | "Solid + tiny-skia + plugins + capabilities + DSL" | "Solid + tiny-skia + plugins + capabilities" | "Solid + tiny-skia + plugins" |
| Bet 4 (capability codegen as differentiator) | preserved | preserved | killed |
| Maintenance shape | grammar fork (permanent) | analyses on standard TS (light) | nothing |
| Risk profile | medium-high | low | medium (strategic) |
| Reversibility | hard to remove constructs once shipped | easy to add constructs later | hard to add codegen back later |

## What the question really is

Strip away the noise and the question is: **how much novel syntax does carbon-native ship, given that the framework's identity does not require it?**

If the answer is "as much as we can get away with, because syntactic leverage is real and the DSL spec is the most distinctive thing about us": Option A. Maximum syntactic surface, maximum maintenance bill.

If the answer is "the analyses are the value; the keywords are decoration": Option B. Ship the visitors, keep the surface minimal, leave the door open for keyword forms later if real users demand them.

If the answer is "we don't need a DSL to ship a small native runtime": Option C. Cheapest, but loses the capability-codegen differentiator that the rest of the roadmap leans on.

## Prior-art summary by precedent

If you index this decision by "which other framework's DSL shape do I want to match":

- **Want to match Vue's `<script setup>`** (rich grammar, multi-engineer compiler team): Option A.
- **Want to match Stencil** (TC39 decorators, stable surface, no preprocessor): Option B.
- **Want to match React Compiler** (analyses on standard syntax, no new shapes): Option B with the worker analysis dropped.
- **Want to match Tauri v2** (hand-written capability manifest, no DSL): Option C.
- **Want to match Solid + Vite alone** (preset-solid, no carbon-specific tooling): Option C.

## My recommendation if you want one

You said don't pre-decide, so I won't. But I'll flag where I'd lean: Option B (subset) is the answer that survives every plausible future. It preserves the load-bearing capability-codegen story (the differentiator vs Tauri), drops the maintenance-heavy preprocessor (the only piece of the build pipeline that's hard to evolve), keeps the door open to add keyword forms later if real users want them, and matches the maintenance shape of every comparable project that has been stable for years (Stencil, React Compiler, `babel-plugin-react`).

Option A is what you'd pick if the syntactic identity of the framework is itself a load-bearing decision. It's defensible if "carbon-native is the framework with the DSL" is the line on the marketing page.

Option C is what you'd pick if you don't believe Bet 4 — if you think the capability-codegen story isn't actually a real differentiator vs hand-written manifests. That's a position someone could honestly hold; it's just one I think the rest of the roadmap is betting against.

But the trade-offs are real and the choice is yours. When you've decided, tell me, and I'll write the consequences across the rest of this folder and into `04-security-and-capabilities/capability-codegen.md`, `05-build-pipeline/babel-future.md`, and `08-framework-layer/`.

## Open sub-questions, downstream of this

Whatever option you pick, these need answers next:

1. **If you go A or B, where does `@needs` live as syntax — TC39 decorator or JSDoc tag?** Decorators have IDE support but are a moving target; JSDoc is more boring. Default: decorator. See `needs-decorator.md`.
2. **If you go B, what's the exact replacement shape for `native fn`?** Typed imports from `@plugins/<name>` is the cleanest answer; see `native-fn-future.md` for the full discussion.
3. **If you go B, does the runtime op-list (`createDrawList`) ship anyway, regardless of whether `draw` keyword form survives?** Probably yes — see `draw-blocks-question.md`.
4. **If you go C, how does capability declaration actually work in the manifest?** The Tauri v2 shape is `capabilities/*.json` with structured kinds; ours would be `[capabilities]` in `carbon.toml`. The exact schema is a `04-security-and-capabilities/` decision.
5. **What happens to the reference implementation in `carbon-ideas/DSL/babel-plugin/src/`?** Under A: ships. Under B: half ships, half is reference material for the codemod. Under C: archived.

These can wait until the load-bearing decision is settled.

# 06 — DSL

This epic is about the small set of TypeScript extensions carbon-native ships under the name "the DSL." It is the most ambivalent epic in the roadmap. Some of what's here is genuinely load-bearing for the framework's identity. Some of it is a clever trick that nobody asked for. The shape of the question is "what survives and what dies," not "what do we build next."

## What "the DSL" actually is

When the source material (`carbon-ideas/DSL/`) talks about "the Carbon DSL," it means a Babel-plugin overlay on top of standard TypeScript / TSX. Files stay `.tsx`. The standard `@babel/parser` reads them. IDEs keep their tooling. The "DSL" is a set of recognised *shapes* — labelled statements, decorators, function calls, `using` declarations — that the plugin matches and rewrites in a Babel pass that runs immediately before `babel-preset-solid`.

The eight constructs the source material commits to, with a phrase each on what they're for:

- `native fn ping = my-plugin.ping;` — a typed wrapper around a plugin command call. Compiles to a `__invokeTyped("my-plugin::ping")` const, with argument and return types pulled from a generated `.d.ts` for the plugin.
- `native signal cpu = sysinfo::cpu_usage;` — a reactive signal bound to a plugin event channel. Compiles to a `nativeSignal(...)` call with type-derived initial values and automatic cleanup.
- `draw Sparkline(props) { rect(...); path(...); }` — a fixed-vocabulary imperative paint body that lowers to a flat Skia op-list. Forbids JSX, `await`, and signal reads inside the body at compile time.
- `on my-plugin.ready (p) { ... }` — an event handler that lowers to `onCleanup(listen("my-plugin::ready", ...))`. The event name is checked at compile time against the plugin manifest.
- `@needs("fs:read:./logs", "net:https://api.example.com")` — a decorator that contributes permission strings to a per-build collector. The collector flushes to a manifest the host enforces. This is the connection point between code and capabilities.
- `using fh = await openFile(p);` — TC39 explicit resource management. Not a carbon-specific transform; the DSL's only role is to make sure native handles implement `[Symbol.dispose]` in their generated `.d.ts`.
- `worker fn fft(samples: Float32Array): Float32Array { ... }` — declares a function that runs on the engine thread. The DSL splits the module into a UI-side proxy (`__workerProxy(...)`) and an engine-side registration (`registerWorker(...)`), and walks the body's free variables to reject captures that would smuggle UI-thread state into the worker.
- `asset("./logo.png")` — a content-addressed bundle reference. The visitor reads the file at compile time, hashes it (BLAKE3-128, 16 hex chars), records the entry in a build manifest, and rewrites the call to `__asset("a3f9c1b2d4e5f607")`.

Of these eight, the source material's own compilation doc (`carbon-ideas/DSL/docs/02-compilation.md`) flags exactly one as architecturally awkward: the textual preprocessor that lets `draw F(...) { }`, `native fn x = a.b`, `native signal x = a::b`, `worker fn f() { }`, and `on a.b (p) { }` parse as labelled statements. That preprocessor is a regex pass that runs before `@babel/parser` reads the file. It rewrites lines, pads to preserve column offsets where possible, and accepts a one-character source-map drift on the `draw F` line as the cost of the design. Everything else in the pipeline is AST-level. The preprocessor is the only piece of textual munging in the build, and it's the single hardest thing about the DSL to evolve, port, or replace.

## Where carbon-native is today

The DSL exists as a spec and reference implementation, not as something the kernel depends on. Files under `carbon-ideas/DSL/babel-plugin/src/` contain a working Babel plugin written against `@babel/core` 7.x. The visitors are real implementations, not placeholders. The runtime helpers in `carbon-ideas/DSL/runtime/src/` define the wire formats (op-list encoding, worker IPC envelope, asset-handle layout) and stub out the engine bindings — those land in `framework/` and would be imported as `@carbon/runtime`.

What that means in practice: today an app author writes `.tsx` with no DSL constructs. The build pipeline runs Babel with `babel-preset-solid` and `@babel/preset-typescript`, then Bun.build, then the bytecode compiler, then LZ4. Nothing stops the app from declaring `@needs(...)` decorators or calling `asset("./logo.png")` — those are valid TypeScript shapes and the runtime helpers exist — but the recognising visitors aren't wired into the active build. The DSL is "shipped as a design," not "shipped as a feature."

This is the right state to be in for the question this epic is asking. We can decide what to ship without breaking anyone, because nobody is using it yet.

## The big question

Three options, with very different cost shapes:

The first option is to **keep all eight** constructs. This is what `carbon-ideas/DSL/` proposes: write the visitors, ship the textual preprocessor, write the type-generation pipeline, write the runtime helpers, write the documentation, write the migration codemods, write the diagnostics with `did you mean` suggestions, build the snapshot-test harness, maintain the eight-construct grammar across DSL major versions for the life of the framework. This is the maximum-leverage answer if the constructs all turn out to be widely used. It is a permanent engineering bill if any of them turn out to be ornamental.

The second option is to **subset** — keep the constructs that earn their weight as analyses on standard TS, drop the ones that require novel syntax. The shape Agent E and Agent D in the triage independently converged on: keep `@needs` (TC39 decorator, no preprocessor needed), `asset()` (already a standard call), `using` (already TC39), and the analyses that back `native fn` (typed plugin imports) and `worker fn` (free-variable analysis on JSDoc-tagged functions or arrow functions). Drop `native fn`/`native signal`/`worker fn`/`on` as keyword forms that require the preprocessor. Drop `draw` blocks as a syntactic construct, possibly keep the runtime op-list as a plain API. Net: the DSL becomes a Babel plugin that runs analyses on standard TypeScript, not a grammar fork.

The third option is to **kill it entirely**. Make capability declarations a TOML manifest the developer hand-writes, like Tauri v2 does. Make plugin command calls plain typed imports from generated `.d.ts` files. Drop assets to a runtime API. Drop draw blocks to a runtime API. Don't ship a Babel plugin at all; configure the pipeline as `@babel/preset-typescript` + `babel-preset-solid` and stop. This is the lowest-maintenance answer. It also discards the one capability-codegen idea that genuinely differentiates carbon-native from Tauri (Bet 4 in `00-the-frame/the-five-load-bearing-bets.md`).

The choice in `keep-subset-or-kill.md` is the most consequential decision in this epic, and it cascades. If you keep, every other file in this folder describes work that ships. If you subset, three of the six per-construct files turn into "lay this construct to rest" notes. If you kill, this whole folder collapses into one file explaining why we don't have a DSL.

## Why this epic is its own folder

For two reasons. First, the DSL touches every other epic. `04-security-and-capabilities/` depends on the `@needs` collector for capability codegen — without `@needs`, the differentiator-vs-Tauri argument has to come from somewhere else. `05-build-pipeline/` is shaped by whether Babel runs visitor passes, AST analyses, or just preset-typescript and preset-solid. `07-renderer/` depends on the op-list runtime that `draw` blocks lower into. `08-framework-layer/` cares whether `nativeSignal` and `listen` are imported from a stable runtime surface. The DSL is the one place these epics meet, and a single folder for it lets each downstream epic point at one decision instead of guessing.

Second, the DSL is unusually open-ended for a 2026 project. Most of what carbon-native is committing to (CPU rasterizer, Solid as the framework, capabilities-as-data, plugin C-ABI) has obvious comparables and a default answer. The DSL doesn't. There is no "the standard JS desktop framework DSL" we can copy. Solid's `babel-preset-solid` is a JSX transform, not a language extension. React Compiler is a React-specific memoisation pass, not a syntax extension. Vue's `<script setup>` is the closest thing to a comparable — a compile-time pass that adds new shapes (top-level `await`, single-file-component conventions) the parser doesn't natively handle — and even Vue did it inside an SFC compiler, not as a Babel pass on plain `.ts` files. Stencil's decorators (`@Component`, `@Prop`, `@Watch`) are a closer comparable: standard TC39 decorators, no preprocessor, type-driven, accepted into the framework as a stable surface. Stencil ships exactly the shape Agent E recommends carbon-native subset to.

The asymmetry between these comparables is worth naming explicitly. **A grammar fork is a permanent eng cost. A Babel-visitor analysis on standard TS is cheap.** Vue's SFC compiler is a several-engineer-team commitment because the surface keeps growing. Stencil's decorator pass is a few hundred lines of code that hasn't materially changed shape in years. The carbon-native DSL is closer to Vue than to Stencil today, and the question is whether that's where it should stay.

## Files in this epic

- **`keep-subset-or-kill.md`** — the load-bearing CHOICE. Three options, what each costs, what each buys, what comparable projects have done, contributor-onboarding tax for each. The answer here drives the rest of the folder.
- **`needs-decorator.md`** — feature brief on the `@needs` decorator. Why it's the highest-leverage construct in the DSL. How it connects to capability codegen in `04-security-and-capabilities/capability-codegen.md`. Why it survives even in the most-aggressive subset.
- **`asset-function.md`** — feature brief on `asset()`. Compile-time content-addressed asset resolution. Already a standard TS function-call shape. Hardest to argue against keeping.
- **`worker-boundary-analysis.md`** — feature brief on the worker free-variable analysis. The interesting analytical work survives whether or not `worker fn` keeps the keyword form.
- **`native-fn-future.md`** — CHOICE. Keep `native fn x = a.b` keyword form (requires preprocessor) vs replace with typed `import { x } from "@plugins/a"` driven by type generation. The biggest single fork of "what does the DSL look like."
- **`draw-blocks-question.md`** — CHOICE. Keep `draw F() { }` blocks vs demote to runtime API (`createDrawList`) vs kill entirely. The op-list runtime is genuinely useful even without the syntax.
- **`textual-preprocessor.md`** — CHOICE. Keep the textual preprocessor (regex rewrite + 1-char source-map drift) vs kill it. Killing it requires reshaping `native fn`/`native signal`/`worker fn`/`on` syntax.
- **`future-evolution.md`** — feature brief. If we keep a DSL subset, how does it grow at v2+? Char-style sugar over standard TS, no new keyword forms.

## What this epic does NOT cover

- **The Babel pipeline itself** — that's `05-build-pipeline/`. This epic is about what the visitors *do*; the pipeline epic is about whether Babel is the right host for visitor work at all (and how to keep warm-rebuild fast given it).
- **Capability enforcement at the host boundary** — that's `04-security-and-capabilities/`. The DSL collects `@needs` strings; the host enforces them. The collection mechanism is here; the enforcement mechanism is there.
- **Type generation from plugin manifests** — that's `03-plugin-system/type-generation.md`. The DSL consumes the generated `.d.ts`; the generator is plugin-system territory.
- **The framework layer's reactive primitives** — that's `08-framework-layer/`. The DSL emits calls into `nativeSignal` and `listen`; what those functions do is the framework layer's problem.
- **Plugin authoring conventions** — that's `03-plugin-system/`. The DSL talks *about* plugins; how plugins are written is a different epic.

## Reading order

If you're new to this folder, read `keep-subset-or-kill.md` first. Almost every other file is downstream of that decision.

If you want to dig into specific constructs, the per-construct briefs (`needs-decorator.md`, `asset-function.md`, `worker-boundary-analysis.md`) are self-contained — they describe the construct, why it earns its weight, and what survives if the keyword form goes away.

If you want to understand the maintenance asymmetry that motivates the subset recommendation, read `textual-preprocessor.md` and `native-fn-future.md` together. They're the two places the "grammar fork vs standard TS" tension is most visible.

If you're trying to decide whether to keep `draw` at all, `draw-blocks-question.md` covers it. The answer probably depends on whether the runtime op-list is going to ship anyway (which is `07-renderer/` territory).

## Status snapshot

The DSL today:

- Specification complete (`carbon-ideas/DSL/docs/01-syntax.md` through `10-framework-integration.md`).
- Reference Babel plugin written against `@babel/core` 7.x. Visitors are real implementations.
- Runtime helpers stubbed; engine bindings pending the framework-layer work.
- Type-generation pipeline (`carbon plugin sync` → `.carbon/types/plugins/<name>.d.ts`) specified, not implemented.
- Diagnostic codes (`NFN001`–`PRE001`) defined, with `did you mean` suggesters specified.
- Snapshot test harness in `__fixtures__/diagnostics/<code>/<case>/` specified.

What's missing:

- Wiring into the active build. Today the build pipeline runs `@babel/preset-typescript` + `babel-preset-solid` + Bun.build, with no DSL plugin in the chain.
- The textual preprocessor exists in `babel-plugin/src/preprocessor.ts` but isn't run by anything that ships.
- No app, demo, or kitchen-sink test exercises the DSL constructs end-to-end.
- The capability codegen story that depends on `@needs` is also unbuilt — see `04-security-and-capabilities/capability-codegen.md`.

The biggest open decision is `keep-subset-or-kill.md`. The biggest pile of unbuilt work is everything downstream of that decision. The biggest opportunity for impact is making `@needs` the load-bearing capability-codegen primitive that distinguishes carbon-native from Tauri at the security ergonomics layer. The biggest risk is that we ship a grammar fork (the keyword forms + preprocessor) before we know whether anyone is going to use those constructs in real apps.

## Open sub-questions

These hover over the whole epic and don't belong inside any single file:

1. **Is the DSL plugin Babel-only, or do we plan an SWC/Oxc port path?** Today's reference implementation is Babel. Bun.build's transformer is SWC-class. If the DSL stays AST-only (no preprocessor), an SWC port is straightforward — visitor patterns translate. If the DSL keeps the preprocessor, an SWC port has to re-implement the textual rewriter in a different language. This is connected to `05-build-pipeline/babel-future.md`.
2. **Does the DSL ship as a separate npm package or bundled into `@carbon/cli`?** The current shape is `@carbon/dsl-babel` and `@carbon/dsl-runtime` as separate packages. That's the right shape if external users compose the plugin themselves; less right if everyone consumes via `carbon dev`.
3. **What's the migration story when we remove a construct?** `carbon dsl migrate <from>-<to>` is specified as a codemod runner. We haven't shipped one yet, and the right answer depends on whether the v1 surface is wide (more codemods over time) or narrow (almost no codemods needed).
4. **Should `@needs` be a TC39 decorator or a JSDoc tag?** Both are pre-parsed by standard TS. Decorators have IDE support today but are a moving target; JSDoc is more boring and slightly uglier. This is downstream of `keep-subset-or-kill.md` but worth flagging.
5. **Does the DSL emit code that imports from `@carbon/dsl-runtime` or from `@carbon/runtime`?** The current spec uses both. Consolidating to one would simplify the dependency graph; splitting makes the DSL's runtime surface independently versionable.

These can wait until the load-bearing decision in `keep-subset-or-kill.md` is settled.

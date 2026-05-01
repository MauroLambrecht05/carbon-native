# Choice: what does Babel become?

This is the load-bearing decision in the build-pipeline epic. Every effort estimate, every dev-loop latency target, and every plugin-author onboarding question downstream of it depends on what Babel ends up doing — or not doing — in the carbon-native pipeline. It's also the file most readers will reach for first, because "we're rewriting the build in Rust" is a noisier announcement than the per-file decisions it contains.

This document lays out the four real options, the numbers behind each, what comparable projects have done, and the question for you to decide. **It does not pre-decide.** When you've chosen, tell me which option, and I'll write the consequences into `bundler-choice.md`, `incremental-graph.md`, the asset-pipeline file, and the corresponding pieces of `06-dsl/`.

## What Babel actually does for carbon-native today

Before evaluating futures, get clear on the present. The shipped pipeline at `cli/src/index.ts` runs Babel with four things stacked on top of each other:

1. **`@babel/preset-typescript`** — strips type annotations, rewrites `enum`, transforms `as` casts, drops `import type`. Pure syntax-level work. Babel is the slowest tool you can pick for this; SWC and Bun's transformer both do it 20–30× faster.
2. **`@carbon/babel-plugin-dsl`** — the carbon-specific work. Six visitors today: `@needs(...)` permission collection, `asset("./...")` content-addressing, `using` (mostly TC39 standard, but the DSL touches the scope), `worker fn` free-variable analysis, `native fn`/`native signal` lowering, `draw F() {}` block recognition (currently via the textual preprocessor that `06-dsl/textual-preprocessor.md` is removing), and a handful of diagnostic visitors. This is where carbon's IP lives. The visitor bodies are 1500–2500 LOC of TypeScript and represent six person-months of accumulated semantic understanding of how the DSL composes with Solid.
3. **`babel-preset-solid`** — Solid's official preset that rewrites JSX into the `template`/`createComponent`/`insert` calls Solid's runtime expects. This is the most semantically nuanced of the presets — it understands JSX shape, attribute reactivity, fragment handling, and is tied tightly to Solid's runtime ABI. It's also actively maintained by the Solid team, so changes track Solid's own evolution.
4. **`@babel/preset-env`** — downlevels modern JS to whatever target the bundle declares. For carbon-native, the target is QuickJS, which supports most of ES2023 already. The downlevel work `preset-env` does is mostly redundant — there's almost nothing left to lower for our target — but it sits in the pipeline because the original config copied a defaults template.

Three of those four (preset-typescript, preset-env, the JSX desugar that's actually inside preset-solid plus what preset-env touches) are mechanical syntax-level transforms. They do not require understanding the carbon DSL. They are exactly what Bun.build's transformer (which is SWC-class — see `bundler-choice.md`) does at 20–30× the speed. **They are duplicate work.**

The DSL plugin is the only pass that does semantically rich rewrites carbon-native owns. It's also the only pass where Babel's ergonomics genuinely shine: `path.replaceWith`, `path.scope.getBinding`, `t.cloneNode` with location preservation, the merging of decorator passes through `legacy: false` — these are the affordances that make a multi-visitor plugin tractable to author. Reimplementing them on `swc_core::ecma::visit::VisitMut` is possible but markedly less ergonomic, and the SWC plugin docs themselves hand-wave "you'll get used to it."

The textual preprocessor (the 100-LOC regex pass that rewrites `draw F() {}` into `draw: function F() {}` so the parser accepts the input as labelled-statements) is the only non-AST step in the pipeline. Sister epic `06-dsl/textual-preprocessor.md` is settled toward removing it: keyword-form constructs (`draw`/`on`/`native fn`/`worker fn`) are being replaced with idiomatic TS shapes (decorators, JSDoc tags, function calls). Once that's gone, every DSL recognition is a real AST shape match — `Decorator { expression: CallExpression { callee: Identifier("needs") } }` for `@needs`, `CallExpression { callee: Identifier("asset"), args: [StringLiteral] }` for `asset()`, `VariableDeclaration { kind: "using" }` for `using`. **This decision is load-bearing for what follows.** With the preprocessor gone, the DSL pass is portable to any AST: Babel's, SWC's, Oxc's, the typescript compiler's, or a hand-rolled walker. Without the preprocessor gone, the DSL pass is married to Babel's pre-parse hook and porting requires reinventing the preprocessor inside the new tool.

## Where time goes today

Per-file Babel cost on a 1 KLOC TSX file in the current pipeline, measured roughly:

| Stage | Wall time | Cumulative |
|---|---|---|
| `@babel/parser` (parse → AST) | 12–25 ms | 12–25 ms |
| `@babel/preset-typescript` (TS strip) | 4–8 ms | 16–33 ms |
| `@carbon/babel-plugin-dsl` (DSL visitors) | 6–15 ms | 22–48 ms |
| `babel-preset-solid` (JSX → reactive) | 5–10 ms | 27–58 ms |
| `@babel/preset-env` (downlevel) | 2–6 ms | 29–64 ms |
| `@babel/generator` (AST → text + map) | 8–15 ms | 37–79 ms |

Call it 40–80 ms per file. Multiply by 200 files (single-threaded): 8–16 seconds. That's the current cold-build number.

Now consider the same workload through Bun's transformer + the DSL pass on Babel:

| Stage | Wall time |
|---|---|
| Bun.build transformer (TS strip + JSX desugar + downlevel + parse) | 1–3 ms per file |
| DSL pass on Babel (parse + visitors + generate) | 15–30 ms per file |

Call it 16–33 ms per file. That's roughly half the time, with no functional change in the output, just because we stopped re-doing in Babel what Bun.build does for free.

Now consider the same workload through Bun's transformer + the DSL pass *as a Rust plugin compiled to WASM*:

| Stage | Wall time |
|---|---|
| Bun.build transformer | 1–3 ms per file |
| DSL pass via SWC plugin (WASM) | 1–3 ms per file |

Call it 2–6 ms per file. That's 10–20× faster than today, putting cold-build for 200 files in the 0.5–1.2 second range single-threaded — and parallelism on top brings it under 200 ms on 8 cores.

These are the three reference points. The four options below are different stops along that continuum.

## Option A: Keep Babel for the DSL pass, drop preset-env and preset-typescript

The minimum-disruption option. The Babel config shrinks to just `@carbon/babel-plugin-dsl` plus `babel-preset-solid`. TypeScript stripping moves to Bun.build's transformer (which already does it correctly and 20× faster). Downlevel becomes a no-op since the QuickJS target already supports ES2023. The DSL plugin and the Solid preset stay where they are.

**What it buys:**

- Cold build cuts roughly in half on the per-file path (from 40–80 ms to 18–35 ms per file). On 200 files single-threaded: 4–8 s instead of 8–16 s. Parallelised across 8 cores: under 1.5 s.
- Zero migration risk for the DSL plugin. The 1500–2500 LOC of visitor logic stays in the language it was written in, on the AST shape it was authored against.
- Zero ABI tracking burden. We don't pin to `swc_core`; we don't worry about Oxc's plugin API stabilising; we don't carry a `wasm32-wasi` build matrix.
- The Solid preset stays under the Solid team's care. When Solid 2.0 ships, we update the preset version; we don't re-port their JSX rewriter to a different AST.
- Contributor pool stays huge. Anyone who's written a Babel plugin can read the DSL visitors and add a new one in an afternoon.
- The downstream compiler is decoupled from the upstream framework. If Solid is replaced (open question in `08-framework-layer/`), the DSL plugin stays intact and only the preset changes.

**What it costs:**

- The DSL pass is still slow per-file. ~15–30 ms each is the floor; that's where Babel's parser + traverse + generate inherently lives. For very large projects (1000+ files), this matters again.
- Babel stays a dependency of the build pipeline forever. Plus its transitive load (around 30 MB on disk for the worker's resident set; ~50 ms cold-import per worker). Acceptable, but not zero.
- The "we're a Rust shop" aesthetic doesn't materialise. People reading the project's deps see `@babel/*` and read it as legacy.
- Visitor authoring stays in TypeScript. For people who'd rather write Rust visitors, this is a no.
- Some tail features Babel doesn't have (Cranelift-fast plugin authorship, true zero-cost incrementality across processes) stay unreachable.

**What comparable projects do:**

- **Vite**: Babel + esbuild stack on Vue/Svelte/Solid templates is exactly this shape. The framework presets stay on Babel; everything else moves to esbuild's transformer. It's the pragmatic mainstream choice.
- **Next.js**: SWC in default + Babel as opt-in fallback for users with custom Babel plugins. The fallback exists because of preset-env / decorator config / vendor-specific Babel plugins, not because Next wants to encourage Babel.
- **Astro**: similar to Vite — esbuild transformer with framework-specific Babel passes.
- **Nuxt**: Babel for Vue templates; esbuild for everything else.

The pattern is the same: "use Babel only where its visitor ergonomics are paying for the cost, otherwise use the fast tool."

**Effort to ship from current state:** **S, ~1–2 weeks.** Remove two preset entries from the Babel config; move TS stripping and JSX target into Bun.build's transformer settings; verify parity tests on the kitchen-sink demo and counter-app. The cache (`build-cache.md`) lands alongside.

**Versions:** Ship in v0.5. This is the P0 commitment in the triage synthesis.

## Option B: Swap the DSL pass to SWC's WASM plugin runner

The middle option. Keep Babel for nothing. Port the DSL visitors to a Rust crate that compiles to a `wasm32-wasi` target via `swc_core`'s plugin system. Distribute the WASM as part of the carbon-native CLI. SWC (or Bun, since Bun's transformer is SWC-class) loads the WASM, hands it the AST, gets back a transformed AST, generates the output.

**What it buys:**

- DSL pass speed drops from 15–30 ms/file to 1–3 ms/file. Cold-build for 200 files single-threaded goes from 4–8 s (Option A) to 0.5–1.2 s. Parallelised: under 200 ms.
- The pipeline is single-tool (Bun + SWC, both in Rust under the hood). The Babel dependency goes to zero.
- The DSL plugin is publishable independently — community consumers (Vite, Rspack, esbuild-via-onLoad) could load the same WASM. The DSL becomes portable rather than carbon-native-internal.
- WASM is sandboxed by construction. The DSL plugin can't read arbitrary files, exec arbitrary commands, or call arbitrary network. This matters at v2 when the plugin marketplace lands and "could a malicious DSL extension exfiltrate code?" becomes a real question.
- Cross-platform distribution is a single `.wasm` artifact. No napi-rs prebuild matrix per OS+arch+libc.

**What it costs:**

- The 1500–2500 LOC DSL plugin gets rewritten in Rust. For a frozen DSL spec, that's 6–10 dev-weeks. The DSL spec is *not* fully frozen today — `06-dsl/` is still settling on what stays — so the realistic estimate is 10–15 weeks on a moving target.
- `swc_core`'s plugin ABI bumps occasionally (roughly 6–12 month cadence). Each bump requires re-building the WASM artifact and pinning the new version. Past projects (the `swc-plugin-styled-components` crate, `swc-plugin-emotion`) have hit this — it's manageable but not zero.
- WASM imposes a 10–30% slowdown vs native Rust. For our workload this is irrelevant (the slowdown is on a tiny absolute number), but it's worth noting.
- The plugin marshals the AST across the WASM boundary on every call. SWC's plugin runner uses `rkyv`-style zero-copy serialization, so the cost is around 2–5 µs per call — fine for our scale, but it's a real cost.
- Visitor authoring becomes Rust. Anyone who wants to add a DSL construct learns `swc_core::ecma::visit::VisitMut` instead of `path.replaceWith`. The contributor pool shrinks.
- The Solid preset stays Babel-only (Solid hasn't published an SWC-flavoured version, and likely won't soon). So Bun.build runs SWC for the DSL pass, then Babel runs the Solid preset. Two parses. Acceptable if both are fast.

Wait — actually, that last point deserves a closer look. If we move the DSL pass to SWC but keep the Solid preset on Babel, we have a two-parse pipeline:

```
TSX  →  [SWC: TS strip + DSL visitors]  →  TSX with DSL lowered  →  [Babel: Solid preset]  →  JS
```

The two-parse cost is ~3 ms (SWC parse) + ~12 ms (Babel parse) = ~15 ms per file, plus visitor work. That's *worse* than Option A (one Babel parse + visitors at 15–30 ms). The SWC win evaporates if the Babel parse is still in the pipeline.

To recover the SWC win, you'd need to also port the Solid JSX rewrite to SWC. Solid's `babel-plugin-jsx-dom-expressions` is the load-bearing one — around 3000 LOC of tightly coupled JSX-to-template-fragments rewriting. Porting that is 6–10 dev-weeks of someone who deeply understands Solid's compile output, and it has to track Solid's evolution (which is active). That's a heavy investment for a framework we might or might not keep (`08-framework-layer/` is open).

**What comparable projects do:**

- **SWC's own ecosystem**: a few WASM plugins exist (`swc-plugin-styled-components`, `swc-plugin-formatjs`), but the model is more "experimental fast path" than "default." SWC's docs caveat that the plugin ABI is improving.
- **Rspack**: uses SWC internally but doesn't expose a WASM plugin API to users; user plugins are Babel for now via a sidecar.
- **Turbopack**: uses SWC internally; user plugins are not yet a stable surface.
- **Vite-with-SWC** (`@vitejs/plugin-react-swc`): SWC for the React preset; framework-specific work.

Nobody's quite shipped a "DSL is a SWC WASM plugin" production system at the scale we'd be doing it. We'd be slightly ahead of the SWC plugin maturity curve.

**Effort to ship from current state:** **L, ~12–16 weeks.** 10 weeks for the DSL visitor rewrite (assuming the spec stops moving), 2 weeks for the WASM build matrix and distribution, 2 weeks for parity tests against the JS plugin (snapshot tests are mandatory; bit-identical output is unrealistic, but semantically equivalent output is required), 2 weeks of buffer for `swc_core` ABI surprises. **Plus an additional 6–10 weeks if you also port Solid's JSX rewriter** to recover the perf win — total 18–26 weeks for the full migration. That's a real engineering project.

**Versions:** Ship in v2.0 at earliest. Risk-adjusted, more like v2.1.

## Option C: Port the DSL pass to Rust on `swc_core`, ship as a napi-rs prebuild + WASM fallback, embedded directly in the pipeline

The end-state option. The DSL is a Rust crate (`carbon-dsl-transform`) that runs as a function call inside the Rust portion of the build pipeline. No WASM plugin runner; no SWC plugin protocol. The DSL is just a Rust function that takes an SWC `Program` AST and mutates it. Distributed both via napi-rs (per-platform `.node` prebuilds for Node-tool interop) and via WASM (browser playgrounds, sandboxed third-party uses).

**What it buys:**

- DSL pass speed at the floor: 0.5–1.5 ms/file. No plugin-protocol marshaling overhead. No WASM bounds-checking penalty (when running natively).
- The pipeline is single-tool, single-language for the build hot path. Bun runs the bundler; the Rust portion of the CLI runs the DSL pass; everything's Rust except the Solid preset.
- Cargo-class ABI stability for the DSL crate. We control the bumps. We don't track an external `swc_core` plugin ABI; we just pin a version of `swc_core` itself and update on our cadence.
- napi-rs prebuilds make the DSL plugin loadable from Node ecosystems. Vite, Rspack, esbuild-via-onLoad, and any community tool can `require('@carbon/dsl-transform')` and call its single exported function. carbon-native's first-party transform becomes a community-consumable artifact.
- WASM fallback covers the long tail — a browser playground showing carbon code lowering, a CI runner without a Rust toolchain, a third-party platform that doesn't ship napi-rs prebuilds for its arch.

**What it costs:**

- The DSL plugin gets rewritten in Rust on `swc_core`. Same 6–10 weeks as Option B for a frozen spec, 10–15 weeks for the moving target.
- napi-rs prebuild matrix: one per (os, arch, libc) — roughly 6–10 prebuilds. CI minutes add up. The matrix is a known pattern (every napi-rs project does it; @swc/core ships 14 sibling packages), but it's not zero ops.
- macOS code signing for the prebuilt `.node` files. Required for distribution on MAS or notarized contexts. Adds a CI step.
- The WASM fallback path is real code. Not maintained by hand; emitted from the same Rust crate via `wasm32-wasi`. But it has to be tested, and it's a second distribution surface.
- The Solid preset is *still* Babel-only. Unless someone ports `babel-plugin-jsx-dom-expressions` to SWC (real work, 6–10 weeks, has to track Solid's evolution), we still need a Babel pass for it. Same two-parse problem as Option B.
- All the caveats of Option B apply at the contributor-pool level. Visitor authoring is Rust.

The Solid-preset issue is what makes Options B and C structurally similar. Option C is just "Option B but you do the napi-rs prebuild distribution instead of pure WASM." Both options have the unsolved problem that the JSX-to-Solid-template rewrite is itself a Babel plugin owned by the Solid team. Until that's ported (or until carbon-native stops using Solid), there's a Babel pass in the pipeline regardless.

**What comparable projects do:**

- **lightningcss**: Rust CSS transformer, distributed via napi-rs to Node ecosystems and as a standalone Rust crate. Production-grade, used by Parcel and others. This is the model.
- **@swc/core**: Rust JS transformer, distributed via napi-rs. Same model.
- **@biomejs/biome**: Rust linter+formatter, distributed via napi-rs. Same model.
- **@parcel/source-map**: Rust sourcemap library, distributed via napi-rs. Same model.
- **rolldown**: Rust bundler from the Vite team, distributed via napi-rs. Same model.

The napi-rs-as-distribution-pattern is well-trodden and the right answer for "Rust core, JS-ecosystem distribution" projects. The decision isn't "is this approach valid" but "is the DSL spec stable enough to commit to a Rust port."

**Effort to ship from current state:** **L, ~14–18 weeks.** 10 weeks for the visitor rewrite, 2 weeks for the napi-rs build matrix, 2 weeks for the WASM fallback, 2 weeks for parity tests, 2 weeks for distribution polish (npm publish flow, prebuild verification, the carbon-native CLI's loader to prefer napi-rs over WASM). **Plus 6–10 additional weeks if you also port the Solid JSX rewriter.** Total 20–28 weeks.

**Versions:** v2.0. Same effort shape as Option B but with a better end-state.

## Option D: Kill the DSL pass entirely

The radical option. There is no DSL pass. Every DSL construct is replaced with an idiomatic TypeScript shape that the existing tools (Bun.build's transformer + Solid's preset) handle without any carbon-specific code. The build pipeline is just Bun.build + Solid preset + bytecode + LZ4. The DSL plugin disappears.

This is what `06-dsl/` calls "the kill option." It's the radical end of the DSL question, and it's worth taking seriously here because it's the simplest answer.

**What gets replaced and how:**

- `@needs(...)` permission collection → a TC39 decorator the developer writes by hand. The capability lockfile is generated by a separate tool (`carbon plugin sync` or a small Rust walker) that reads the source files looking for `@needs(...)` calls. No build-pass involvement.
- `asset("./...")` → a function call. The runtime takes a path string and resolves it at runtime against the asset manifest. **This regresses significantly** — we lose compile-time existence check, build-time hash-deduplication, and the static asset manifest. The user typos a path; the app fails at runtime instead of build. Probably unacceptable.
- `using` → TC39 standard, no transform needed. Already a no-op.
- `worker fn` → `const f = workerFn(function f() {})` runtime call. The free-variable analysis (which prevents UI-thread captures) becomes a lint rule running outside the build, or an ESLint plugin. Slower feedback loop.
- `native fn`/`native signal` → typed imports from `@plugins/<name>`, driven by the type generator (`type-generation.md`). Already mostly the plan.
- `draw F() {}` blocks → a runtime API: `createDrawList(($) => { $.rect(...); })`. Already mostly the plan in `06-dsl/draw-blocks-question.md`.

So most of the DSL replacements are already what `06-dsl/` is moving to. The exceptions are:

- The asset compile-time check. This is the load-bearing reason to keep some build-pass logic. If it has to ship, you have a build pass.
- The worker free-variable analysis. Could be a lint, but the build-time rejection has stronger guarantees.
- The capability collector. Could be a separate walker outside the build, but then it's a second tree walk.

**What it buys:**

- The pipeline is Bun.build + Solid preset + bytecode + LZ4. Nothing carbon-native-specific. Build performance is at the platform's floor.
- Zero ongoing investment in DSL maintenance. No spec, no visitors, no parity tests, no plugin distribution.
- Onboarding is "you already know how to build a Solid app; carbon-native is just Solid plus some plugins." No DSL learning curve.
- Plugin authors don't need to understand DSL constructs. The framework surface is plain TS.

**What it costs:**

- The `asset()` compile-time check goes away. Or it lives in a separate walker that has to run on every save, with its own latency budget.
- The capability collector becomes a separate walker. The `carbon.permissions.lock` is no longer a build-pipeline output; it's a separate command. CI has to run it; PR diffs surface it via git, not via the build.
- The worker boundary check becomes a lint rule. Faster authorship feedback (in-editor squiggle), but no build-time guarantee that worker functions don't capture UI state.
- carbon-native loses its "DSL as a permission system" pitch. The differentiator (capabilities derived from `@needs` annotations, machine-checked drift detection) becomes "we have a small linter that reads `@needs` annotations." Less interesting marketing.
- This option only works if `06-dsl/` settles on "kill" rather than "subset." Today the bias in `06-dsl/` is toward "subset" — keep the load-bearing analyses (`@needs`, `asset()`, the worker check) and drop the keyword-form constructs.

**What comparable projects do:**

- **Solid itself**: no DSL. Just JSX + reactive primitives. The simplest thing that works.
- **Astro**: a small DSL (frontmatter + component slots) but most of the source-side authoring is plain HTML/JSX.
- **Tauri**: no DSL. Plain TS with a runtime API for IPC.
- **Vite**: no DSL. Plain TS with framework presets.

Most production frameworks don't have a DSL. carbon-native having one was always a non-mainstream choice.

**Effort to ship from current state:** **M, ~6–10 weeks.** Mostly the work in `06-dsl/`: replace each DSL construct with its TS-shape equivalent, write the standalone capability walker, write the worker-boundary lint, decide what to do about the asset check (probably keep it as a small build-pass — at which point this isn't quite "kill" anymore). The work overlaps with `06-dsl/dsl-subset-question.md`.

**Versions:** Could ship in v0.5 if `06-dsl/` settles fast. More realistically v1.0.

## Comparison table

| Dimension | A: Drop presets, keep DSL on Babel | B: DSL → SWC WASM plugin | C: DSL → Rust + napi-rs | D: Kill DSL |
|---|---|---|---|---|
| Effort to ship | 1–2 weeks | 12–16 weeks (28 with Solid port) | 14–18 weeks (28 with Solid port) | 6–10 weeks |
| DSL pass speed (per file) | 15–30 ms | 1–3 ms | 0.5–1.5 ms | 0 (no pass) |
| Cold build (200 files, 8 cores) | <1.5 s | <300 ms | <200 ms | <300 ms |
| Babel still in pipeline? | Yes (DSL + Solid preset) | Yes (Solid preset only) | Yes (Solid preset only) | Yes (Solid preset only) |
| DSL visitor language | TypeScript | Rust | Rust | n/a |
| Distribution shape | npm package | wasm32-wasi WASM | napi-rs prebuilds + WASM | n/a |
| Spec freeze required? | No | Yes (rewrite blocks on it) | Yes | Partly (06-dsl/ moves to "kill") |
| Compile-time `asset()` check | Yes | Yes | Yes | No (or separate walker) |
| Capability collector in build | Yes | Yes | Yes | Separate walker |
| Worker free-var check at build | Yes | Yes | Yes | ESLint rule |
| Contributor pool for DSL | Huge (TS) | Medium (Rust) | Medium (Rust) | n/a |
| Marketing pitch | "We're fast" | "We're a Rust shop" | "We're a Rust shop with napi-rs distribution" | "We're just Solid + plugins" |
| Risk profile | Very low | Medium-high (ABI churn, spec freeze) | Medium-high | Medium (DSL spec churn) |

## What about Bun.build's transformer specifically — is that already SWC?

This question shows up in the source material (`carbon-ideas/production/runtime-v1/02-build-pipeline.md` says esbuild; `carbon-ideas/production/babel-and-modules/02-babel-migration-strategy.md` says SWC for the output pass; current state uses Bun.build) and it deserves a direct answer.

Bun's transformer is not literally SWC the npm package. It's a hand-written transformer in Zig as part of Bun's monolithic codebase. But functionally — speed, AST shape coverage, syntax fidelity, sourcemap quality — it's in the same league as SWC and has been since around mid-2024. Bun's TS strip is roughly the same speed as SWC's; Bun's JSX desugar is roughly the same shape; Bun's ESM bundling has the same tree-shaking quality. **For carbon-native's purposes, "Bun.build's transformer" and "SWC's transformer" are interchangeable as of 2026.** This is `bundler-choice.md`'s point and you can read more there.

The implication for this CHOICE document: the convergence is "Bun.build does the output-pass work for free." Options A, B, and C all keep Bun.build as the bundler and the transformer. None of them adds SWC as a separate dependency. Options B and C use SWC's *plugin* infrastructure (the WASM runner; the `swc_core` crate) but not SWC-the-bundler. The bundler stays Bun.build.

If you ever want to swap Bun out for esbuild or Rolldown, the swap is straightforward: their transformers are similarly SWC-class, and the DSL pass is upstream of the bundler so it doesn't care which bundler runs after.

## What does the textual preprocessor's removal change?

Today the DSL plugin is married to Babel because the textual preprocessor sits inside Babel's `parserOverride` hook. The preprocessor rewrites `draw F() {}` into `draw: function F() {}` so the parser accepts the input as labelled-statement-with-function-body, then the visitors recover the function from `path.body.body[0]`. That preprocessor is the only thing in the pipeline that operates on text rather than AST.

Once `06-dsl/textual-preprocessor.md` ships its decision toward "remove" — which means the DSL no longer accepts the keyword forms (`draw`/`on`/`native fn`/`worker fn`) and instead expects idiomatic TS shapes (function calls, decorators, JSDoc tags) — the preprocessor disappears. From that point forward, every DSL recognition is a real AST shape match. The visitors become trivially portable to any AST: Babel's, SWC's, Oxc's, the typescript compiler's.

This is what unblocks Options B and C. Without the preprocessor's removal, B and C are 4–6 additional weeks of "implement a textual preprocessor in Rust as a parser hook" — uglier and unnecessary if the DSL drops its keyword-form recognitions. With the removal in place, B and C are just "rewrite visitors against `swc_core::ecma::visit`."

For Option A, the preprocessor's removal is also helpful but not load-bearing: Option A keeps Babel either way.

For Option D, the preprocessor's removal is mandatory (Option D requires `06-dsl/` to fully kill the keyword forms).

## What the question really is

Strip away the noise and the question is: **how much engineering investment is going into the DSL pass, and on what schedule?**

If the answer is "make the obvious fast wins now, leave the DSL on Babel": Option A. Ships in two weeks. Cold build under 1.5 s on 8 cores. Warm build under 50 ms with the cache. This is the boring answer and it's the one the triage synthesis (`_archive/00-triage-synthesis.md` decision 2.3) recommends.

If the answer is "we want a single-language Rust pipeline and the DSL spec is freezing soon": Option C. Ship in v2.0. 14–28 weeks of focused work depending on whether you also port the Solid preset. End-state is the cleanest.

If the answer is "WASM-first plugins are the project's future and we want to be on that path": Option B. Same effort shape as C but with a less mature distribution story. Probably not the right pick — Option C strictly dominates B for our use case (we already need Rust prebuilds for the kernel, adding napi-rs for the DSL is a small marginal cost).

If the answer is "the DSL is an experiment that didn't pay off, we want to fold back to plain Solid": Option D. Ships in 6–10 weeks. Loses the "capability codegen as a build artifact" pitch. Might be the right call if `06-dsl/` decides the DSL was over-scoped.

## Prior-art summary by precedent

If you index this decision by "which other framework's pipeline shape do I want to match":

- **Want to match Vite/Astro**: Option A. TS-on-fast-tool, Babel only where it has to be.
- **Want to match Next.js with SWC**: Option C. Rust core, napi-rs distribution.
- **Want to match Tauri**: Option D. No DSL; just plain TS plus plugin runtime calls.
- **Want to match nothing in particular and optimize for incremental progress**: Option A.

## My recommendation if you want one

You said don't choose for you, so I won't. But I'll flag where I'd lean: **Option A is the lowest-risk, highest-leverage move to make next.** It ships in two weeks, halves the cold build immediately, and survives every subsequent decision. It does not commit to or against B/C/D — you can promote A's output to B or C later by porting the visitors to Rust on `swc_core`, or to D later by removing the visitors entirely. The build cache (`build-cache.md`) compounds with all four options.

Where I'd lean against: Options B and C as v1 commitments. The DSL spec is not yet stable enough to commit to an 18–28 week port. Doing the port now lands an artifact pinned to a half-baked spec; doing it after `06-dsl/` settles for six months lands an artifact pinned to the final spec, with one-third the rework risk.

Option D is interesting but it's really a `06-dsl/` decision smuggled into this file. If `06-dsl/` decides "kill," Option D follows automatically. If `06-dsl/` decides "subset" (the current bias), then A is the corresponding build-pipeline answer.

The trade-offs are real and the choice is yours. Tell me which option, and I'll write the consequences across `bundler-choice.md`, `incremental-graph.md`, the asset-pipeline file, and the corresponding pieces of `06-dsl/`.

## Open sub-questions

Whatever option you pick, these need answers next:

1. **If you pick A or D, do we still publish `@carbon/babel-plugin-dsl` to npm for community consumers?** Yes if we want third-party tools (Vite plugins, Rspack plugins, esbuild plugins) to support the carbon DSL. Marginal cost — we're already maintaining the plugin internally.
2. **If you pick B or C, what's the Solid-preset story?** Three sub-options: (i) keep the Babel pass for the Solid preset (two-parse pipeline, modest perf hit); (ii) port `babel-plugin-jsx-dom-expressions` to SWC (6–10 weeks of someone who knows Solid deeply, has to track Solid's evolution); (iii) replace Solid with a purpose-built reactive system that has a SWC-flavored preset by construction (`08-framework-layer/char-or-solid-question.md`). Each is a multi-month project on its own.
3. **If you pick D, what happens to the load-bearing analyses (`@needs`, `asset()`, worker boundary)?** They become separate walkers running outside the build, or small build passes that do only the analysis without the lowering. Either way they need a place to live.
4. **What's the on-ramp for community Babel plugins after we drop preset-env / preset-typescript?** Tauri-style: we don't run third-party Babel plugins at all; the build pipeline is closed. Or Vite-style: `babel.config.js` opt-in for users who specifically want Babel passes for vendor-specific reasons. Mostly nobody needs this for our target audience, but the question is worth deciding once.
5. **Cache-key sensitivity to Babel/preset versions.** The cache key (`build-cache.md`) includes `dsl_plugin_version` and `preset_options_hash`. Bumping the Solid preset version (or Babel itself) invalidates the entire cache. Acceptable; rare event. Worth a sentence in the cache documentation.
6. **Sourcemap composition across two parses.** If you end up in the two-parse world (Bun.build transformer + Babel for Solid preset), sourcemap composition is more delicate — `@parcel/source-map`'s `applySourceMap` handles it, but each pass must emit a real (not identity) map. Property test in CI.

These can wait until the option is picked.

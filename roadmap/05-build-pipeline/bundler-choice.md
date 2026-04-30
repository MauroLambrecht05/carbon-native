# Choice: which bundler?

The source material disagrees with itself about which bundler carbon-native should use. Three docs, three different recommendations:

- `carbon-ideas/production/runtime-v1/02-build-pipeline.md` lays out a pipeline diagram with **esbuild** as the bundler. It's the most concrete of the three documents, with shell commands and a worked example of how `--bundle --format=esm --platform=neutral --target=es2022 --minify` would chain into the rest of the pipeline.
- `carbon-ideas/production/babel-and-modules/02-babel-migration-strategy.md` recommends **SWC for the output pass**, citing a 25× speedup over Babel-the-printer and the maturity of `swc_core`'s plugin model.
- `carbon-ideas/features/architecture/09-dsl-and-build-pipeline.md` (D-081) ranks bundlers and verdicts **esbuild for the app, with Rolldown to track**, while D-082 says "custom `carbon dev` on top of esbuild's incremental API."

The actually-shipped pipeline in `cli/src/index.ts` uses none of these. It uses **Bun.build**, presumably because the CLI is already on Bun and Bun's bundler is right there.

This file lays out why those three recommendations are less in conflict than they look, what the convergence is, and what the trade-offs against esbuild and Rolldown actually are if you wanted to swap. **It does not pre-decide,** but it explains why the question is shorter than it appears once you account for what each tool's transformer actually does.

## The convergence

The three docs disagree on the surface but agree on the underlying need: **a bundler whose transformer is fast enough that you don't have to do TypeScript stripping, JSX desugaring, and modern-syntax downlevel in a separate pass.** Babel is the implicit baseline they're all replacing — Babel is slow, the docs say, so the bundler we pick has to bring its own fast transformer or the savings disappear.

The candidates were:

- **esbuild** — Go-based bundler with a Go-based transformer. The transformer does TS strip, JSX desugar, and downlevel. ~50–100× faster than Babel on parse+print. Mature, stable API, used by Vite for the cold-bundle path.
- **SWC** — Rust-based transformer (and bundler, but the bundler is less commonly used). ~20× faster than Babel on the same workloads. Plugin ABI for adding custom transforms.
- **Bun.build** — Zig-based bundler with a Zig-based transformer that, as of mid-2024, is in the same speed class as SWC (within ±20% on most benchmarks). The bundler does ESM bundling, tree-shaking, minification, and the transformer is functionally equivalent to SWC's for our purposes.

What this means concretely: when you read "use SWC for the output pass" in `02-babel-migration-strategy.md`, you can substitute "use Bun.build's transformer" without changing the meaning. The two are interchangeable. SWC the npm package isn't literally inside Bun, but Bun's transformer occupies the same slot in the pipeline and runs at the same speed.

So the "three-way disagreement" is really:

| Doc | Says | Means |
|---|---|---|
| runtime-v1/02-build-pipeline.md | "esbuild" | "a fast bundler-with-transformer" |
| babel-and-modules/02-babel-migration-strategy.md | "SWC for output pass" | "a fast transformer that replaces Babel's print + downlevel" |
| architecture/09-dsl-and-build-pipeline.md | "esbuild for app" | "a fast bundler-with-transformer" |

All three agree we want a fast tool to do the mechanical syntax-level work. The remaining choice is which fast tool — esbuild, SWC-the-bundler, Bun.build, or Rolldown.

## What carbon-native has today (and the practical default)

The shipped pipeline uses Bun.build, in-process inside the same Bun process that runs Babel + the DSL plugin + the CLI. There's no IPC; there's no separate bundler process. The CLI calls `Bun.build()` directly, hands it the post-DSL TSX strings as virtual modules, and gets back an ESM blob.

This works. It also costs zero migration effort. The decision matrix below uses Bun.build as the baseline; "switching to esbuild" is a real choice with an effort cost, not a default.

## What the bundler actually has to do

Strip away the noise and there are five things any candidate has to do:

1. **Bundle ESM modules.** Resolve imports, walk the graph, output a single (or chunked) JS blob. All four candidates do this competently. Tree-shaking quality varies, with Rolldown best-in-class, esbuild good, Bun.build good, SWC's bundler less mature.
2. **Run the transformer.** TS strip + JSX desugar + downlevel. This is where the speed gap to Babel lives. esbuild, Bun.build, and SWC are all in the 1–3 ms/file range. Rolldown uses Oxc for parsing, slightly faster yet.
3. **Compose with the DSL pass output.** The DSL pass (whichever option lands in `babel-future.md`) emits TSX strings — DSL constructs lowered, JSX still present. The bundler takes those as input. This is "feed me processed virtual modules" and all four candidates support it (esbuild via plugin `onLoad`, Bun.build via plugin `onLoad`, SWC's bundler via custom resolver, Rolldown via Rollup-shape plugins).
4. **Emit external markers for `carbon:*` virtual modules.** `carbon:plugin/clipboard`, `carbon:asset/<hash>`, `carbon:capability/...` are virtual modules that the runtime resolves at load. The bundler has to produce `import` statements that the kernel's loader recognises and rewires. All four candidates support marking imports as external.
5. **Produce a sourcemap.** Composed across the DSL pass, the transformer pass, and the bundle pass. Composition via `@parcel/source-map`. All four candidates emit sourcemaps; quality varies on edge cases (esbuild and Bun are reliable, SWC has known bugs with mixed range/point mappings, Rolldown is improving).

The bundler also has to do small things — minification (acceptable cost from any of them), output module formats (all four support ESM and CommonJS-equivalent for Node interop, neither of which we use at runtime), and asset emission for non-JS files (we handle assets at the DSL-pass level via `asset()`, so the bundler doesn't need to).

## Option A: Bun.build (status quo)

The current bundler. Built into Bun; called via `Bun.build()` in the same process as the CLI.

**What it buys:**

- Zero migration cost. Already works.
- In-process call from the CLI. No IPC. No subprocess spawn. No JSON-on-stdio.
- Bun's transformer is SWC-class. ~1–3 ms/file for TS strip + JSX desugar.
- The Bun runtime is already required for the CLI (per the language-choice decision in `01-cli/language-choice.md`'s Option A or D). Bringing in Bun.build is free at the dependency level.
- Tree-shaking is good. Not Rolldown-tier, but better than esbuild on some shapes (Bun's tree-shaker handles re-export chains a bit more aggressively).
- Minification is included. No separate Terser/swc-minify step.
- Bun.build emits CommonJS-flavored ESM by default which the QuickJS bytecode compiler accepts; this is the format we already ship.

**What it costs:**

- Coupling to Bun. If the CLI ever moves off Bun (full Rust rewrite, per `01-cli/language-choice.md` Option B), the bundler has to come along or be replaced. With Pattern B (Rust CLI spawning Bun for the build pipeline), Bun.build still works but only inside the Bun sidecar.
- Plugin ecosystem is small. Bun.build's plugin API is fine but less battle-tested than esbuild's `onResolve`/`onLoad`. Few community plugins exist.
- Bundling speed is slightly behind Rolldown for the largest projects. For carbon-native's typical 200-file scale this is invisible.
- Bun's transformer is not literally SWC; it's hand-written in Zig. On rare edge cases (proposed-stage TC39 syntax, unusual decorator placements) it may diverge from SWC's output. We've not hit any in the kitchen-sink demo, but it's a risk you can't dismiss with someone else's batterytest.

**What comparable projects do:**

- **Bun's own ecosystem**: Bun.build is the bundler. Bun's TS-on-Bun apps build with it.
- **Nothing else mainstream uses Bun.build**. It's a Bun-specific tool. Other frameworks that need a fast bundler picked esbuild or SWC for ecosystem-portability reasons.

**Effort to ship (vs current):** zero. Already shipped.

## Option B: esbuild

The mainstream choice for fast bundling. Used by Vite for the cold-bundle path, by Astro, by Remix, by approximately every TS-flavored framework that wanted to be fast in 2021.

**What it buys:**

- Best plugin ecosystem of any fast bundler. Hundreds of community plugins exist; the API (`onResolve`/`onLoad`/`onStart`/`onEnd`) is stable and well-understood.
- Process-able as a subprocess from any host language. esbuild is a Go binary; you spawn it with stdio. This makes it trivial to run from a Rust CLI (per `01-cli/language-choice.md` Option B/D) without the Bun dependency.
- Mature sourcemap quality. Edge cases shake out years ago.
- Battle-tested at scale. Vite, Bun-the-bundler-as-fallback, Astro, Remix, every Vercel framework — all run esbuild in production for millions of build invocations a day.
- The transformer is roughly the same speed as Bun's and SWC's. Within ±20% on most workloads.

**What it costs:**

- esbuild is a Go binary with a stable but slowly-evolving API. New TC39 syntax lands in esbuild quarters or years after V8 ships it. We've not needed any TC39 stage-1 features for carbon-native, so this is theoretical, but it's a real constraint.
- Tree-shaking is good but not best. Cases involving re-export chains or namespace imports (`import * as foo`) are sometimes treated conservatively.
- Plugin authorship is JS-via-Go-IPC. Plugin functions run in Node (or Bun); they communicate with esbuild over a stdio protocol. There's per-plugin overhead (~10–50 µs per `onLoad` call). For carbon-native's small set of plugins this is invisible.
- esbuild is single-package single-binary and ships its own everything. There's no "use a different parser" or "use a different transformer" — you take the whole package or you don't.
- Adding esbuild to a Bun-on-CLI pipeline means importing the esbuild npm package, which carries a Go binary per platform. ~10 MB on disk per `node_modules` or per Bun cache.

**What comparable projects do:**

- **Vite**: esbuild for cold bundling, Rollup for production builds, `@vitejs/plugin-react-swc` for React's transformer.
- **Astro**: esbuild for the build path.
- **Remix**: esbuild for the build path.
- **Sveltekit**: Vite (esbuild + Rollup).
- **Tauri**: doesn't bundle JS itself; defers to the user's framework's bundler.

esbuild is the safe choice. It's also the choice that matches the source material's `runtime-v1/02-build-pipeline.md`.

**Effort to ship from current state:** **S, ~1 week.** Add esbuild as a dep; replace the `Bun.build()` call with `esbuild.build()`; verify the output is byte-equivalent on a fixture; ensure plugin `onLoad` shape matches what the DSL pass expects. The two APIs are similar enough that the swap is mostly mechanical.

## Option C: SWC bundler (`@swc/core` + `@swc/swcpack`)

SWC is primarily a transformer; the bundler (`swcpack`) is a less-developed sibling. Mentioned for completeness because the source material recommends "SWC for the output pass."

**What it buys:**

- Same transformer speed as Bun's. (Actually, Bun's transformer is engineered to match SWC's, so this is equal-or-slightly-slower.)
- Plugin model via `swc_core` (Rust crates compiled to WASM). Mature for transformers; less developed for bundler-level concerns.
- napi-rs distribution; runs out of the Node ecosystem natively.

**What it costs:**

- The bundler (`swcpack`) is significantly less mature than esbuild or Bun.build. It's been "coming soon" for years.
- The SWC project's resources are mostly going into the transformer and the Rspack/Next.js integration; the standalone bundler is not a priority.
- No carbon-native-shaped success stories that we can cite. This would be a "we're early adopters of SWC's bundler" position, which is uncomfortable for a load-bearing piece of infrastructure.

**What comparable projects do:**

- Rspack uses `swc_core` for the transformer, but `rspack`'s bundler is its own Rust implementation, not `swcpack`.
- Next.js uses `swc_core` for the transformer, but the bundler is webpack (or Turbopack).
- Nobody we can find uses `swcpack` as the production bundler.

**Effort to ship from current state:** **M–L, ~3–5 weeks.** Includes hardening time for `swcpack`'s edge cases that haven't been worked out at scale. Probably not worth it.

**Recommendation:** **Don't.** SWC's transformer is great; SWC's bundler is not where you want to invest production time.

## Option D: Rolldown

The Vite team's Rust port of Rollup. Built atop Oxc (the Rust-based parser/transformer that's slightly faster than SWC). Pre-1.0 in 2026 but moving fast; Vite 6+ uses it as an opt-in fast-path.

**What it buys:**

- Best-in-class tree-shaking. Inherits Rollup's reputation.
- Best-in-class parsing speed (Oxc is ~50–75% faster than SWC for the parse phase).
- Rollup-compatible plugin API. Massive ecosystem inheritance — most Rollup plugins work as-is.
- Active development by the Vite team. The Vite core's eventual move to Rolldown is on the roadmap.

**What it costs:**

- Pre-1.0 in 2026. ABI surface and edge-case behaviour are still settling. Production commitment now is committing to a moving target.
- Distribution is napi-rs prebuilds (same model as `@swc/core`, `@parcel/source-map`, `lightningcss`). Adds a per-platform binary surface; the `node_modules` for a Rolldown-using project carries 10+ sibling packages.
- The carbon-native CLI doesn't currently load napi-rs prebuilds. Adding that capability is some work (mostly resolved by Bun's near-Node-compat N-API).
- Few production stories. Vite 6's opt-in is the leading edge of adoption.

**What comparable projects do:**

- **Vite 6+**: Rolldown as opt-in.
- **The Vite team itself**: working toward Rolldown as default.
- Otherwise nobody at scale yet.

**Effort to ship from current state:** **M, ~2–3 weeks.** Add Rolldown via napi-rs; rewire the `Bun.build()` call to `rolldown.build()`; verify output parity on the kitchen-sink demo. The risk surface is "Rolldown changes behaviour between 0.x releases" — non-zero.

## Comparison table

| Dimension | A: Bun.build (current) | B: esbuild | C: SWC bundler | D: Rolldown |
|---|---|---|---|---|
| Effort to ship from today | 0 | 1 week | 3–5 weeks | 2–3 weeks |
| Transformer speed (TS+JSX+downlevel) | 1–3 ms/file | 1–3 ms/file | 1–3 ms/file | 0.5–2 ms/file |
| Bundler maturity | Production, narrow ecosystem | Battle-tested at scale | Pre-mature | Pre-1.0 |
| Tree-shake quality | Good | Good | Good | Best-in-class |
| Plugin ecosystem size | Small | Huge | Small | Inherited from Rollup (huge) |
| Sourcemap quality | Reliable | Reliable | Some known bugs | Improving |
| Process model | In-process with Bun CLI | Subprocess (Go binary) | In-process Node/napi-rs | In-process Node/napi-rs |
| Coupling to CLI language | Tight (Bun-native) | Loose (any language) | Bun/Node | Bun/Node |
| Risk profile | Low | Very low | High | Medium |
| Future-proof | While CLI stays on Bun | Forever | Bet on swcpack maturing | Bet on Rolldown 1.0 |

## What the question really is

Strip away the comparison and the question is: **does it matter which fast bundler we pick, given they're all in the same speed class?**

For carbon-native specifically: not much. The pipeline is bottlenecked on the DSL pass (whichever option lands in `babel-future.md`) and on the bytecode compiler at the end. The bundler in the middle is fast enough across all four candidates that swapping among them changes total wall-clock time by maybe ±100 ms at the project sizes we care about.

What does matter is **CLI-bundler coupling**. The choice in `01-cli/language-choice.md` shapes which bundler is the natural fit:

- If the CLI is **TS-on-Bun (status quo)**: Bun.build is right there. Picking it is the boring choice. (Option A.)
- If the CLI is **full Rust**: spawning Bun as a sidecar costs 50 ms per build but gives you Bun.build for free. Or spawning esbuild as a Go subprocess avoids the Bun dependency entirely. esbuild looks slightly cleaner here. (Option B.)
- If the CLI is **hybrid (Rust shell, Bun for build)**: same situation as TS-on-Bun for build-pipeline purposes. Bun.build is free. (Option A.)
- If the CLI is **full Zig**: spawning Bun or esbuild are both subprocess concerns; pick whichever ships easier on the Zig host. Probably esbuild because Bun's APIs are unfamiliar from Zig. (Option B.)

The decision tree is short. **Bun.build for Pattern A or D (CLI on Bun); esbuild for Pattern B (CLI in Rust spawning a bundler subprocess).** Rolldown becomes interesting at v1.5+ when it's stable; SWC's bundler is unlikely to ever become interesting given the SWC team's other priorities.

## What about Vite?

Vite is mentioned in some source material as a possibility. It's not on the table, and it's worth saying why.

Vite is a **dev server plus bundler**. Its dev server (the part that does HMR) is web-only — it serves browser modules over HTTP and relies on the browser's module loader for the dev-time loading model. carbon-native doesn't have a browser; it has a kernel that loads bytecode. Vite's HMR primitives (`hot.accept`, `hot.dispose`) are useful design references for our HMR (`reactive-hmr.md`), but Vite's runtime isn't usable.

Vite's bundler-for-production-builds is Rollup (or Rolldown going forward). If we wanted the Rollup bundler, Option D is the path; using Vite as a wrapper around it adds complexity for no benefit.

The right framing: borrow Vite's ideas (HMR design, plugin lifecycle hooks, dev/build mode parity) but don't import Vite itself. This is what `carbon-ideas/features/architecture/09-dsl-and-build-pipeline.md`'s D-082 says, and it's the right read.

## What changes downstream of this decision

- **Build cache (`build-cache.md`)** is bundler-agnostic. The cache caches per-file DSL-pass output, before the bundler runs. The cache hit means "skip re-running the DSL pass on this file"; the bundler still runs to compose the modules into a bundle. Pick any bundler; the cache works the same way.
- **Incremental graph (`incremental-graph.md`)** is bundler-agnostic in shape but bundler-specific in implementation. The graph tracks per-file dependencies; on file change, the bundler is asked to re-bundle with the changed file. esbuild has an incremental API (`build({ incremental: true })`); Bun.build's incremental story is less developed; Rolldown inherits Rollup's `watch` mode. Pattern A or D with Bun.build means we maintain incrementality at the pipeline level (the cache + the graph) and treat each `Bun.build()` call as a full bundle. Pattern B with esbuild can lean on esbuild's incremental API.
- **Reactive HMR (`reactive-hmr.md`)** is bundler-agnostic. HMR happens after the bundler emits; the diff is at the JS-module level on top of whatever the bundler produced.
- **Asset pipeline (`asset-pipeline.md`)** is bundler-agnostic. Assets are resolved at the DSL pass (`asset("./...")` is rewritten to `__asset("hash")`) before the bundler sees the source. The bundler treats the asset content as opaque external bytes.
- **Type generation (`type-generation.md`)** is bundler-agnostic. Type generation happens in `carbon plugin sync`, not in the bundle pipeline.

So the bundler choice is well-isolated. Most of the build-pipeline epic doesn't care which bundler runs.

## Prior-art summary by precedent

- **Want to match Vite/Astro/Remix**: esbuild (B).
- **Want to match Next.js/Rspack**: SWC for the transformer + custom bundler. We'd be doing this with Bun.build (A) or esbuild (B), since SWC's bundler is the wrong pick.
- **Want to match Tauri**: Tauri delegates bundling to the user's framework. We can't (carbon-native is the framework). Falls back to esbuild (B) or Bun.build (A).
- **Want to match Bun's own ecosystem**: Bun.build (A).
- **Want to be ahead of the curve**: Rolldown (D), accepting pre-1.0 risk.

## My recommendation if you want one

**Stay on Bun.build (Option A) until the CLI's language settles.** The convergence in this file is "any of these tools will work; the differences are small." The cost of switching to esbuild is one week of work and the benefit is "we're not coupled to Bun"; the cost of switching to Rolldown is two-three weeks of work and the benefit is "tree-shaking is slightly better and we're early on the next-gen bundler."

If the CLI moves to full Rust (`01-cli/language-choice.md` Option B), revisit and pick esbuild — it's the cleanest "bundler we spawn as a subprocess" choice, and it's been the production answer for five years. Rolldown is worth swapping to once it hits 1.0 and the Vite-default-switch happens (probably 2027).

The wrong choice in this file is "spend three weeks now switching to Rolldown to be ahead." Rolldown is good but pre-1.0; we have other places where engineering time has higher leverage (the build cache, the incremental graph, reactive HMR).

The trade-offs are real and the choice is yours. When you've decided, tell me, and I'll write the consequences across `incremental-graph.md` and the rest of this epic.

## Open sub-questions

1. **What's the minification story?** Bun.build minifies inline. esbuild minifies inline. Rolldown uses `oxc-minify` or external minifiers. Pick whatever the bundler does; don't add a separate Terser pass.
2. **Source-map fidelity for QuickJS bytecode.** QuickJS bytecode has some source location info but loses range mappings. The composed sourcemap (DSL pass + bundler + bytecode) needs to map JS-byte-offsets-in-bundle back to original-TSX-line. The bundler's sourcemap is only the middle hop; the final composition is via `@parcel/source-map` (`incremental-graph.md`).
3. **Plugin model for the bundler step.** We don't run third-party bundler plugins today; the DSL pass is upstream and produces ready-to-bundle TSX strings. If we ever want to expose a bundler-plugin API to community authors, esbuild's is most familiar; Bun's is fine; Rolldown's is Rollup-shaped (which is Vite-shaped, which is most familiar to web developers).
4. **Chunk splitting for code-splitting.** Not v1.0 scope. carbon-native ships a single bundle; if we ever want to lazy-load route components, the bundler's chunking story matters. esbuild and Rolldown both handle this; Bun.build does too. Defer.
5. **CSS handling.** carbon-native doesn't use CSS at runtime (no DOM). But asset imports for `.css` files (treated as text resources) flow through the bundler's text-asset path. All four candidates handle text assets. Trivial.

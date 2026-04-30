# Vite Replacement: bun-build + Babel

## Verdict: **SHIP**

The bun-build + Babel pipeline replaces Vite in the carbon-mini build path.
It produces a functionally identical bundle in roughly half the wallclock and
a slightly smaller output, with no observed regressions.

## Approach

`buildBundleWithBabel` (cli/src/build-pipeline.ts) calls `Bun.build` with a
single plugin (`carbon-babel`) that intercepts every `.tsx`/`.ts`/`.jsx`/`.js`
source file outside `node_modules` and runs `@babel/core.transformSync` on
it. Each file goes through Babel **twice** (see "Two-pass" below):

* Pass A — our visitors:
  * **carbon-transforms-babel** (`packages/vite-plugin-carbon-transforms/src/babel.ts`):
    strips `console.{log,debug,info,trace}` and `if (DEBUG) {}` blocks.
  * **carbon-tailwind-babel** (`packages/vite-plugin-tailwind/src/babel.ts`):
    compiles static `class="…"` JSX attributes into inline `style={{…}}`
    objects via the same `resolveTailwindClass` table that the Vite plugin
    uses.
* Pass B — `babel-preset-solid` configured for `generate: "universal"` +
  `moduleName: "carbon-mini-runtime"`. Emits JSX → `_$createElement` /
  `_$createTextNode` / `_$insertNode` / `_$setProp` / `_$insert` calls into
  the carbon-mini runtime, exactly like vite-plugin-solid does.

Babel's output goes back to Bun with the original loader (`tsx`/`ts`/`jsx`/`js`)
so Bun's TS/JSX stripper handles whatever Babel leaves behind (`declare`,
type-only imports, etc). This sidesteps adding `@babel/preset-typescript` to
the chain — fewer modules to load, faster transforms.

The Vite-or-bun decision lives in `buildProject` (cli/src/steps.ts):

```ts
if (backend === "mini" && process.env.CARBON_USE_VITE !== "1") {
  await buildMiniBundle(projectDir);
} else if (hasVite) {
  await buildVite(projectDir);
  await buildShell(projectDir);
} else {
  await buildBundle(projectDir);
}
```

The `CARBON_USE_VITE=1` env var is an escape hatch that forces the old path
for benchmarking / regression triage. Webview2 / verso continue to use Vite
for the UI bundle untouched.

### Why two passes

In a single Babel pass, plugin visitors are merged and visited per node in
plugin order. `babel-plugin-jsx-dom-expressions` (the engine inside
`babel-preset-solid`) registers a `JSXElement` visitor that **replaces** the
JSXElement on enter — once that happens, Babel never traverses into the
inner attributes, so our `JSXAttribute` visitor never sees a single `class=`.

Splitting into two `transformSync` calls (~5 ms overhead per call) is far
simpler than reaching into `babel-plugin-jsx-dom-expressions` to re-order
its work, and the cost is invisible in the wallclock.

### Why a Bun.build plugin (not "transform to temp dir, then bun build")

Two reasons. First, the temp-dir round-trip costs ~30 ms (write each
transformed file, then re-read inside bun). Second, the plugin path is the
intended Bun extension point — Bun's plugin API is stable enough for our
use case and gives us a single process rather than a fs+spawn round-trip.

## Measured before/after

Wallclock from `Get-Date` start to `carbon build --force` exit, n=5 each.
Includes everything: cache hash, source walk, build, bytecode compile,
artifact write, CLI shutdown.

| Scenario       | run0 | run1 | run2 | run3 | run4 | **median** |
|----------------|------|------|------|------|------|------------|
| Vite (old)     | 1126 | 1103 | 1144 | 1395 | 1382 | **1144 ms** |
| bun+Babel (new)|  799 |  660 |  633 |  655 |  650 |  **655 ms** |

**Savings: 489 ms (43%) at the wallclock.**

Inner pipeline timing (bun-build + babel only, excluding cache hash +
bytecode compile + spawn):

| step               | time          |
|--------------------|---------------|
| Babel (1 file × 2 passes) | ~100 ms |
| Bun.build (bundle + minify) | ~20 ms  |
| **total inner**    | **~125 ms** (vs ~700 ms Vite) |

Bundle size:

| pipeline       | dist/bundle.js |
|----------------|----------------|
| Vite (old)     | 16 384 B       |
| bun+Babel (new)| 15 129 B       |

Both bundles produce the same Solid universal output structure (`_$setProp`
/ `_$insert` calls into `carbon-mini-runtime`); the size delta is mostly
about Bun's slightly tighter minifier output and a smaller helper preamble.

Bytecode compile (.qbc.zst) ran successfully on the new bundle and the
resulting binary loaded into carbon-mini.exe; visual proof in
`C:\tmp\new-pipeline.png` (window shows "carbon-mini counter" / "Count: 0"
/ blue Increment button with full Tailwind styling).

## Limitations / caveats

* **Vite plugin packages keep their old `index.ts` exports.** I added
  Babel-shaped equivalents alongside (`src/babel.ts`) rather than rewriting
  the public API — anyone still using carbon-tailwind / carbon-transforms
  with their own Vite project picks up no breaking changes.
* **Only mini.** The webview2 / verso backends still use Vite for HTML +
  asset emission. Porting them is a follow-up: the pipeline above doesn't
  emit HTML or copy assets and would need extending to do so.
* **Two-pass Babel.** Costs ~5 ms vs single-pass — invisible at this scale
  but worth knowing if a future profile hunts for ms.
* **`@babel/core` and `babel-preset-solid` are now CLI dependencies.**
  Adds ~2 MB to the CLI's `node_modules`. They're hot-loaded, but lazy-
  imported in `steps.ts` so cache-hit `carbon build` runs don't pay the
  ~50 ms module-evaluation cost.
* **Vite is still a CLI dep** because webview2 / verso need it. Once those
  backends migrate, Vite can be dropped from cli/package.json.
* **`vite.config.ts` in `examples/mini-counter/` is now dead code** for
  carbon-mini specifically — the new pipeline doesn't read it. Left in
  place because it documents the intended plugin chain and unblocks anyone
  who wants to fall back via `CARBON_USE_VITE=1`. Safe to delete later.
* Solid's `package.json#exports` condition map is honored via Bun.build's
  `conditions: ["production"]` plus `define: { "process.env.NODE_ENV":
  "production" }`. If solid-js ever adds a condition we don't pass, the
  bundle will pick up its dev build (and bloat). Fix by extending
  `conditions`.

## Files touched

* `cli/package.json` — added `@babel/core` + `babel-preset-solid` deps
* `cli/src/steps.ts` — added `buildMiniBundle` step, dispatched on
  `backend === "mini"`
* `cli/src/build-pipeline.ts` — **new** — implements the bun-build + Babel
  flow
* `packages/vite-plugin-tailwind/src/babel.ts` — **new** — Babel-plugin
  shape of the existing carbon-tailwind transform
* `packages/vite-plugin-carbon-transforms/src/babel.ts` — **new** —
  Babel-plugin shape of carbon-transforms

## Files left alone (per task brief)

* `cli/src/cache.ts`
* `cli/src/commands/dev.ts`
* `cli/src/index.ts`
* `runtimes/mini/src/main.rs`
* The existing public Vite-plugin entry points in
  `packages/*/src/index.ts`

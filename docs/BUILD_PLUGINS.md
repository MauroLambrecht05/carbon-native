# Carbon build-time plugins (Layer 4)

The build plugins live under `packages/carbon-vite-plugin-*` and at
`packages/vite-plugin-*`. They run at bundle time, never at app runtime, so
they have zero runtime cost on the shipped binary.

This document is the canonical reference for what each plugin does, the
order they sit in the chain, and how the chain is wired into the
two build pipelines (Vite for `webview2` / `term`; Bun.build for the
`mini` backend).

## The chain (in order)

```
1. carbon-vite-plugin-imports        (resolveId + load: carbon:* virtual modules)
2. carbon-vite-plugin-assets         (load: shader/text inline; pass-through for images)
3. carbon-vite-plugin-dev            (transform: dev-only injection, no-op in prod)
4. carbon-vite-plugin-fast-import    (transform: three.js → carbon-fast-math rewrite)
5. carbon-vite-plugin-ink-shim       (resolveId + transform: ink → carbon-term-runtime)
6. carbon-vite-plugin-transforms     (transform: console + DEBUG-block strip)
7. carbon-vite-plugin-tailwind       (transform: class="…" → style={{}})
8. vite-plugin-solid / babel-preset-solid (JSX → universal renderer calls)
```

Plugins 1-3 are the new "import-and-asset surface"; everything below was
already in place. The chain lives in two implementations that share the
same source — the Vite path picks them up through the user's
`vite.config.ts`, and the Bun.build path picks them up via the small
adapter in `cli/src/build-pipeline.ts`.

## Plugins

### `carbon-vite-plugin-imports`

Resolves `import { ... } from 'carbon:*'` virtual modules into named
re-exports of runtime globals installed by the matching native plugin:

```ts
import { AudioContext } from 'carbon:audio';
```

becomes (at build time):

```js
export const AudioContext = globalThis.AudioContext;
```

Built-in specifiers:

| Specifier         | Backed by         |
| ----------------- | ----------------- |
| `carbon:audio`    | `carbon-audio`    |
| `carbon:image`    | `carbon-image`    |
| `carbon:canvas`   | `carbon-canvas`   |
| `carbon:fs`       | `carbon-fs`       |
| `carbon:notify`   | `carbon-notify`   |
| `carbon:tray`     | `carbon-tray`     |

Each plugin can ship a `packages/<plugin>/carbon-plugin.toml` manifest to
override the hardcoded list. See the `manifest.js` source for the schema.

The same plugin runs a **capability validation pass**: every `carbon:*`
import must correspond to a plugin granted in `carbon.toml [plugins]` or
the build fails with a pointer to the offending source file.

### `carbon-vite-plugin-assets`

Adds shader and text inlining on top of Vite's existing asset pipeline:

| Extension                            | Behavior                                |
| ------------------------------------ | --------------------------------------- |
| `.wgsl` `.glsl` `.frag` `.vert`      | inlined as `export default "<source>"`  |
| `.txt` `.md`                         | inlined as `export default "<source>"`  |
| `.png` `.jpg` `.jpeg` `.webp` `.avif`| pass through to Vite (URL string)       |
| `.json`                              | pass through to Vite (parsed)           |

### `carbon-vite-plugin-dev`

Dev-only code injection. Splices a small prelude (≈ 1 KB) into the bundle
entry that wires:

- `globalThis.__CARBON_DEV = true` + `globalThis.__carbonDebug(…)`
- a top-level error overlay shim (`addEventListener('error' / 'unhandledrejection')`)
- HMR helpers `__carbon_hmr_register / __carbon_hmr_dispatch`

Activates when `vite serve` runs, or when `CARBON_DEV=1` is in the env.
In production builds (`carbon build` without `CARBON_DEV=1`) the plugin
is a no-op — every transform returns `null`.

## Pipeline integration

### Vite path (`webview2`, `term`, future backends)

Each example's `vite.config.ts` opts the plugin chain in directly. e.g.
the audio-demo:

```ts
import { defineConfig } from "vite";
import solid from "vite-plugin-solid";
import { carbonImports } from "carbon-vite-plugin-imports";
import { carbonAssets } from "carbon-vite-plugin-assets";
import { carbonDev } from "carbon-vite-plugin-dev";
import { carbonTailwind } from "carbon-vite-plugin-tailwind";
import { carbonTransforms } from "carbon-vite-plugin-transforms";

export default defineConfig({
  plugins: [
    carbonImports(),
    carbonAssets(),
    carbonDev(),
    carbonTransforms(),
    carbonTailwind(),
    solid({ solid: { generate: "universal", moduleName: "carbon-mini-runtime" } }),
  ],
  // …
});
```

### Bun.build path (`mini` backend)

`cli/src/build-pipeline.ts` registers the same three plugins via a Vite-shape
→ Bun.build adapter, then runs the existing two-pass Babel pipeline. The
adapter's source is in the same file — see the
`adaptVitePluginsForBun` / `runVitePluginTransforms` helpers.

The carbon-fast-import plugin is not yet wired into the Bun.build path
(it's currently only used through the explicit `from 'carbon-fast-math'`
import in the canvas-demo-r3f example); its resolution lives in the
follow-up Layer 4 milestone.

## How to add a new build-time plugin

1. Create `packages/<plugin-name>/` mirroring the existing plugin shape:
   `package.json` with `"main": "./src/index.js"`, an `src/index.js`
   that exports a Vite-plugin-shaped factory, an `src/index.d.ts`, and a
   `test/<name>.test.js`.

2. If the plugin needs to participate in the `mini` backend, import it
   into `cli/src/build-pipeline.ts` and append it to the `carbonPlugins`
   array. Place it BEFORE the carbon-babel onLoad if it needs to see
   pre-Babel source; place it AFTER (via the transform-list invocation
   inside the babel onLoad) if it should see the post-Babel JSX-compiled
   output.

3. If the plugin only needs to run for non-`mini` backends, the
   `vite.config.ts` of each example using it is the right place — the CLI
   has nothing to do.

4. Cross-link it from this document and from
   `docs/ARCHITECTURE_RULES.md`'s Layer 4 section.

## Hard constraints

- **No new transitive deps in user bundles.** Virtual modules emitted by
  the imports plugin compile to nothing more than `globalThis.X` reads.
- **No runtime cost.** Every plugin only runs at build time.
- **No source-map rewrites that drop continuity.** Plugins return `map: null`
  only when the generated content is small + isolated (the dev prelude,
  the carbon:* virtual modules); larger transforms must preserve maps.

## See also

- `ARCHITECTURE_RULES.md` — why Layer 4 plugins exist and what belongs here
- `OVERVIEW.md` — where the build pipeline sits in the overall architecture
- `PLUGIN_LOADER.md` — runtime-side counterpart (Layer 2)
- `PLUGIN_AUTHOR_GUIDE.md` — writing a Layer 2 native plugin (the other side
  of the `carbon:*` virtual modules)

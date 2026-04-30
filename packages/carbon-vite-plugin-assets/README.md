# carbon-vite-plugin-assets

Vite plugin for non-JS imports in carbon apps. Adds shader / text inlining
on top of Vite's existing asset pipeline.

## What it adds

| Extension                              | Behavior                                |
| -------------------------------------- | --------------------------------------- |
| `.wgsl` `.glsl` `.frag` `.vert`        | inlined as `export default "<source>"` |
| `.txt` `.md`                           | inlined as `export default "<source>"` |
| `.png` `.jpg` `.jpeg` `.webp` `.avif`  | passes through to Vite (URL string)     |
| `.json`                                | passes through to Vite (parsed)         |

## Usage

```ts
import { defineConfig } from "vite";
import { carbonAssets } from "carbon-vite-plugin-assets";

export default defineConfig({
  plugins: [carbonAssets()],
});
```

```ts
// in your app
import vertShader from "./vert.wgsl";  // string of WGSL source
import fragShader from "./frag.glsl";  // string of GLSL source
import logo       from "./logo.png";   // URL string into dist/assets/
```

## Options

| Option                | Type       | Default | Notes                          |
| --------------------- | ---------- | ------- | ------------------------------ |
| `debug`               | `boolean`  | `false` | Log per-file routing.          |
| `extraTextExtensions` | `string[]` | `[]`    | Add more text-inlined formats. |

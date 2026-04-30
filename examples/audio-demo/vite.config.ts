import { defineConfig } from "vite";
import solid from "vite-plugin-solid";
import { carbonTailwind } from "carbon-vite-plugin-tailwind";
import { carbonTransforms } from "carbon-vite-plugin-transforms";

// carbon-mini build pipeline:
//   1. carbon-transforms (scaffold; future home of decorators/macros)
//   2. carbon-tailwind (scaffold; future home of class -> style compiler)
//   3. vite-plugin-solid configured for the universal renderer — emits
//      JSX as calls to functions exported from `carbon-mini-runtime`.
//   4. vite library build into dist/bundle.js (single ESM, no chunks),
//      which carbon-mini.exe loads at startup.
//
// To override the embedded font, drop a TTF at assets/font.ttf in the
// project; the runtime prefers it over the build-time-subset Roboto.
export default defineConfig({
  plugins: [
    carbonTransforms({ debug: true }),
    carbonTailwind({ debug: true, warnUnknown: true }),
    solid({
      solid: {
        // The universal preset: JSX compiles to module-level calls instead
        // of dom-* helpers, so we get to define what `<view>`, `<text>`,
        // `<button>` mean in our scene-graph.
        generate: "universal",
        moduleName: "carbon-mini-runtime",
      },
    }),
  ],
  build: {
    // Library mode: single self-contained ESM bundle.js (no code-splitting,
    // no HTML, no asset chunks) — that's what rquickjs evaluates at startup.
    lib: {
      entry: "counter.tsx",
      formats: ["es"],
      fileName: () => "bundle.js",
    },
    rollupOptions: {
      output: {
        // Inline everything; runtime has no module loader.
        inlineDynamicImports: true,
      },
    },
    target: "esnext",
    minify: "esbuild",
    emptyOutDir: true,
  },
});

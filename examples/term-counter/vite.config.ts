import { defineConfig } from "vite";
import solid from "vite-plugin-solid";
import { inkShim } from "carbon-vite-plugin-ink-shim";

// carbon-term build pipeline:
//   1. carbon-vite-plugin-ink-shim: rewrites `from 'ink'` → `from 'carbon-term-runtime'`
//      so existing Ink apps compile without source changes.
//   2. vite-plugin-solid configured for the universal renderer — emits
//      JSX as calls to functions exported from `carbon-term-runtime`.
//   3. vite library build into dist/bundle.js (single ESM, no chunks),
//      which carbon-term.exe loads at startup.
//
// Passing --watch runs in dev mode (carbon-term --dev polls for bundle changes).
export default defineConfig({
  plugins: [
    // Ink-compatibility shim: rewrite ink → carbon-term-runtime.
    inkShim({ debug: false }),
    solid({
      solid: {
        // Universal preset: JSX compiles to module-level calls instead
        // of dom-* helpers, letting us define what <Box>, <Text>, etc.
        // mean in the carbon-term scene-graph.
        generate: "universal",
        moduleName: "carbon-term-runtime",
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

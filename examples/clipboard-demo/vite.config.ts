import { defineConfig } from "vite";
import solid from "vite-plugin-solid";
import { carbonTailwind } from "carbon-vite-plugin-tailwind";
import { carbonTransforms } from "carbon-vite-plugin-transforms";
import { carbonImports } from "carbon-vite-plugin-imports";

// clipboard-demo build pipeline:
//   1. carbon-imports — resolves `import "carbon:clipboard"` to the
//      virtual re-export module (one property read each from globalThis).
//      ALSO does the capability check: fails the build if `clipboard` is
//      not declared in carbon.toml [plugins].
//   2. carbon-transforms (scaffold).
//   3. carbon-tailwind (scaffold).
//   4. vite-plugin-solid in `universal` mode — JSX compiles to calls into
//      carbon-mini-runtime so `<view>`, `<text>`, `<button>` map to the
//      scene graph.
//   5. vite library build → dist/bundle.js (single ESM, no chunks).
export default defineConfig({
  plugins: [
    carbonImports({ debug: true }),
    carbonTransforms({ debug: true }),
    carbonTailwind({ debug: true, warnUnknown: true }),
    solid({
      solid: {
        generate: "universal",
        moduleName: "carbon-mini-runtime",
      },
    }),
  ],
  build: {
    lib: {
      entry: "counter.tsx",
      formats: ["es"],
      fileName: () => "bundle.js",
    },
    rollupOptions: {
      output: {
        inlineDynamicImports: true,
      },
    },
    target: "esnext",
    minify: "esbuild",
    emptyOutDir: true,
  },
});

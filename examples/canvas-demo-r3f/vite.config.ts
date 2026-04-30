import { defineConfig } from "vite";
import solid from "vite-plugin-solid";
import { carbonTailwind } from "carbon-vite-plugin-tailwind";
import { carbonTransforms } from "carbon-vite-plugin-transforms";

// canvas-demo-r3f: same plugin chain as canvas-demo, with the addition of
// solid-three-fiber's package being pulled in as a workspace dep. The
// inner three.js scene tree uses our custom universal renderer (created
// per-Canvas internally); the outer carbon-mini scene tree uses the same
// universal renderer mode that the rest of the kitchen apps use.
export default defineConfig({
  plugins: [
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

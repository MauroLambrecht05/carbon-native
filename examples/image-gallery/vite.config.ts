import { defineConfig } from "vite";
import solid from "vite-plugin-solid";
import { carbonTailwind } from "carbon-vite-plugin-tailwind";
import { carbonTransforms } from "carbon-vite-plugin-transforms";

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

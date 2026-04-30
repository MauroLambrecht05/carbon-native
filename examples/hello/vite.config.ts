import { defineConfig } from "vite";
import solid from "vite-plugin-solid";
import { carbonCssCompat } from "../../cli/src/vite-plugin-css-compat";

export default defineConfig({
  plugins: [carbonCssCompat(), solid()],
  // Relative asset paths so file:// loading (WebView2) and http:// loading
  // (verso loopback server) both resolve correctly.
  base: "./",
  server: {
    port: 5173,
    strictPort: true,
  },
  build: {
    outDir: "dist/ui",
    emptyOutDir: true,
    target: "esnext",
  },
});

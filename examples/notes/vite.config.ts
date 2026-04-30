import { defineConfig } from "vite";
import solid from "vite-plugin-solid";
import { carbonCssCompat } from "../../cli/src/vite-plugin-css-compat";

export default defineConfig({
  // Pre-1.0 Servo (Verso backend) doesn't yet implement CSS Grid or a few
  // newer declarations. The compat plugin lowers grid -> flex so the same
  // source renders identically in WebView2 and in Servo. No-op in browsers
  // that already support these features (we still ship the lowered CSS in
  // the bundle, but flex is universal).
  plugins: [carbonCssCompat(), solid()],
  // Use relative paths so the bundled HTML works under both the runtimes/verso
  // loopback HTTP server (http://127.0.0.1:<port>/index.html) and the
  // file:///.../dist/ui/index.html the WebView2 runtime uses. Without this,
  // /assets/foo resolves to filesystem root under file:// and the page is blank.
  base: "./",
  server: { port: 5174, strictPort: true },
  build: { outDir: "dist/ui", emptyOutDir: true, target: "esnext" },
});

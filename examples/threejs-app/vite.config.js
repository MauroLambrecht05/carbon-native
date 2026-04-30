import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// NOTE: the carbon-vite-plugin-tauri-shim plugin was removed in Phase 1.5δ.
// Phase 5 will re-introduce a carbon-native version of the shim (or the port
// will rewrite imports outright). Until then this app is a stub package
// reference — `bun install` resolves cleanly without the missing dep.
export default defineConfig({
  plugins: [react()],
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

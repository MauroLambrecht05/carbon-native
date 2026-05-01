import { defineConfig } from "@carbon/cli";

export default defineConfig({
  app: {
    name: "Counter",
    id: "com.example.counter",
    version: "0.1.0",
  },
  window: {
    title: "Counter",
    width: 480,
    height: 360,
    resizable: true,
  },
  build: {
    entry: "./src/main.ts",
    target: "skia",
  },
  // Populated by `carbon plugin create <name> --use-rust|--use-zig`.
  // Each entry points at a folder under ./plugins; the CLI builds the
  // shared library and the host loads it at startup.
  plugins: [
    // { path: "./plugins/my-plugin", lang: "rust" },
  ],
});

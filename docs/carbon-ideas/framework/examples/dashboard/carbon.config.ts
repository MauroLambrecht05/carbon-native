import { defineConfig } from "@carbon/cli";

export default defineConfig({
  app: {
    name: "Dashboard (Char)",
    id: "com.example.char-dashboard",
    version: "0.1.0",
  },
  window: { title: "Dashboard", width: 720, height: 480, resizable: true },
  build: { entry: "./src/main.ts", target: "skia", framework: "char" },
  plugins: [
    // { path: "./plugins/sysinfo", lang: "rust" },
  ],
});

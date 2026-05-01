import { defineConfig } from "@carbon/cli";

export default defineConfig({
  app: {
    name: "Counter (Char)",
    id: "com.example.counter-char",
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
    framework: "char",
  },
  plugins: [],
});

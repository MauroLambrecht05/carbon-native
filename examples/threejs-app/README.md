# tauri-threejs (Carbon port)

A carbon-native port of [erikpa1/tauri_threejs](https://github.com/erikpa1/tauri_threejs).
React + react-three-fiber + three.js, rendered via WebView2 under the
carbon-webview2 runtime.

## First-run setup

Drop a `tmp.jpg` under one of the asset paths so `<img>` has something to
render:

```
%APPDATA%\tauri-threejs-0.1.0\assets\tmp.jpg
```

(or place it inside this project's `assets/` folder; both are scoped in
`carbon.toml [app.capabilities] protocol.asset`.)

## Run

```
cd examples/tauri-threejs
bun install
carbon dev
```

`carbon dev` orchestrates:
- Vite (UI bundle, `src/index.js` → `dist/ui/`)
- bun build of `src/shell.ts` → `dist/shell.js`
- `carbon-runtime.exe` (WebView2 backend) loads both, hot-reloads on save.

## What's where (vs the upstream Tauri repo)

| Tauri | Carbon |
|---|---|
| `src-tauri/tauri.conf.json` | `carbon.toml` |
| `src-tauri/src/main.rs` (per-app Rust host) | shared `runtimes/webview2/` binary |
| `src-tauri/icons/` | not yet (pending `carbon package` workflow) |
| `@tauri-apps/api/path` | `src/carbon/path.js` |
| `@tauri-apps/api/tauri` (`convertFileSrc`) | `src/carbon/asset.js` |
| `tauri.protocol.asset.assetScope = ["$APP/assets/*"]` | `[app.capabilities]` `protocol.asset` |
| `react-scripts start` (CRA) | `vite` |

# tauri-threejs (Carbon port) — implementation notes

Started as a clone of [erikpa1/tauri_threejs](https://github.com/erikpa1/tauri_threejs).
**All Tauri-specific files are gone**, the React/three.js source is unchanged
except for one import-path swap, and the runtime side has the missing pieces
the app needs to actually work.

## What got removed

| Removed | Reason |
|---|---|
| `src-tauri/` (14 files + 15 icons) | Tauri Rust host. Carbon ships a shared `runtimes/webview2/` binary; per-app Rust isn't needed. Icons go to a future `carbon package` workflow. |
| `package-lock.json`, `yarn.lock` | Tauri-era lockfiles. We use `bun install` → `bun.lock`. |
| `public/index.html` | CRA template. Vite uses our root `index.html`. |
| `README.old.md` | CRA-default scaffold. |
| `@tauri-apps/api` from `package.json` | Replaced with `carbon-api` (shared package, see below). |

## What got added

### Shared package — `packages/carbon-api/`

The JS-side `@tauri-apps/api` replacement is a **shared package**, not a
per-app folder. Every future Tauri port (Markora, Yaak, Pot, …) imports
from the same place.

| File | Purpose |
|---|---|
| `packages/carbon-api/package.json` | Name `carbon-api`. Examples depend via `"carbon-api": "file:../../packages/carbon-api"`. |
| `packages/carbon-api/src/client.js` | RPC client: `invoke(fn, args)` → `window.ipc.postMessage` → shell handler → `carbon:ipc` event back. |
| `packages/carbon-api/src/path.js` | `path.join`, `path.resourceDir`, `path.appDir` — async, route through `invoke()` to host bindings. |
| `packages/carbon-api/src/asset.js` | `convertFileSrc(filePath)` — synthesizes a URL the WebView fetches via the registered custom protocol. |
| `packages/carbon-api/src/index.js` | Re-export barrel: `export * as path; export { convertFileSrc, invoke }`. |

### App-local (this example)

| File | Purpose |
|---|---|
| `src/shell.ts` | Runs in carbon-runtime's QuickJS context. Implements `__carbon_dispatch(fnName, argsJson)` for `path.join` / `path.resourceDir` / `path.appDir`. App-specific because each app declares which RPCs it exposes. |
| `src/StorageManager.jsx` | One-line edit: `import { join, resourceDir, appDir } from "@tauri-apps/api/path"` → `import { path, convertFileSrc } from "carbon-api"; const { join, resourceDir, appDir } = path;`. The other 30 lines are untouched. |

### Runtime-side (in `runtimes/`, applies to all webview2 apps)

| File modified | What landed |
|---|---|
| `runtimes/core/src/config.rs` | New `[app.capabilities]` field: `protocol.asset = ["${APP}/assets/**", ...]` (mirrors Tauri's `tauri.protocol.asset.assetScope`). |
| `runtimes/core/src/shell.rs` | Two new host bindings: `__carbon_path_join(parts: string[]): string` and `__carbon_resource_dir(): string`. Both always-available — no capability gate (they don't touch the filesystem). |
| `runtimes/webview2/src/main.rs` | Registers a `carbon-asset` custom protocol via `wry::WebViewBuilder::with_custom_protocol`. wry maps it to `https://carbon-asset.localhost/<path>` on Windows, `carbon-asset://localhost/<path>` elsewhere. URL is decoded → capability-checked → file is read → mime guessed → returned. |
| `runtimes/webview2/Cargo.toml` | Direct `globset = "0.4"` dep for the asset capability check. |

Both `carbon-core` and `carbon-runtime` rebuild cleanly:
```
$ cargo build --release   # in runtimes/core, then runtimes/webview2
Finished `release` profile [optimized] target(s)
```

## Translation table (Tauri → Carbon)

| Tauri | Carbon |
|---|---|
| `src-tauri/tauri.conf.json` | `carbon.toml` |
| `src-tauri/src/main.rs` (per-app Rust host) | shared `runtimes/webview2/` binary |
| `src-tauri/icons/` | not yet (pending `carbon package` workflow) |
| `@tauri-apps/api/path` `{ join, resourceDir, appDir }` | `carbon-api/path` (calls `invoke("path.*", args)`) |
| `@tauri-apps/api/tauri` `convertFileSrc` | `carbon-api/asset` (URL synthesis) |
| `tauri.allowlist.all = true` | explicit `[app.capabilities]` block |
| `tauri.protocol.asset.assetScope = ["$APP/assets/*"]` | `[app.capabilities] "protocol.asset" = ["${APP}/assets/**", ...]` |
| Tauri's `asset://` (or `https://asset.localhost/` on Windows) | `carbon-asset://` (or `https://carbon-asset.localhost/` on Windows) |
| `tauri.bundle.{icon, identifier, ...}` | future `carbon package` config |
| `react-scripts start` (CRA) | `vite` |

## Run

```
cd examples/tauri-threejs
bun install
carbon dev
```

Drop a `tmp.jpg` somewhere covered by `protocol.asset` (e.g.
`%APPDATA%\tauri-threejs-0.1.0\assets\tmp.jpg` or this project's
`assets/tmp.jpg`) for the `<img>` to render.

## Honest caveats

- **`<World/>` is commented out in `src/App.jsx` upstream**, so the default
  code path only renders the converted-asset `<img>`, not the three.js
  scene. Uncomment to exercise WebGL.
- **The runtime side compiles and the structure is sound**, but the live
  end-to-end run is not done in this session. The IPC dispatcher path
  (UI → invoke → wry IPC handler → carbon_core::ipc::dispatch → shell →
  return) is the same path `examples/hello` already exercises today.
- **MIME guessing in `serve_asset`** is by extension. Good enough for static
  assets; fancy cases (signed PNGs, Range requests) aren't wired.
- **No `Range` header support** in the asset handler. Fine for `<img>`,
  not fine for streaming `<video>` seeks. Add when needed.

## File layout

```
examples/tauri-threejs/
├── carbon.toml             window + capabilities (incl. protocol.asset)
├── package.json            React + three.js + carbon-api (file: dep)
├── vite.config.js          vite + @vitejs/plugin-react
├── jsconfig.json           lets .jsx work without TS strictness
├── index.html              Vite root entry
├── README.md               run instructions
├── PORT_NOTES.md           this file
├── public/                 favicon, logos, manifest, robots (verbatim from upstream)
└── src/
    ├── index.js            React entry (unchanged)
    ├── App.jsx             unchanged
    ├── App.css             unchanged
    ├── World.jsx           three.js scene (unchanged)
    ├── StorageManager.jsx  one-line import swap to carbon-api
    └── shell.ts            RPC handlers for path.*

packages/carbon-api/        ← shared, used by every Tauri-port app
├── package.json
├── README.md
└── src/
    ├── index.js            re-export barrel
    ├── client.js           invoke() RPC
    ├── path.js             join, resourceDir, appDir
    └── asset.js            convertFileSrc
```

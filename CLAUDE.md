# Claude instructions for carbon-native

## What this project is

Desktop-app framework with three renderer backends:
- `runtimes/webview2/` — wry + WebView2 (Chromium webview), `carbon-runtime.exe`
- `runtimes/mini/` — tiny-skia + Taffy + fontdue + rquickjs + Solid universal renderer, no webview, `carbon-mini.exe`
- `runtimes/verso/` — versoview sidecar (Servo), `carbon-runtime-verso.exe`

All three share the same `carbon.toml` config + `shell.js` IPC dispatcher convention. Apps in `examples/` build with Vite + Solid and run on any backend.

## Building

Always activate the toolchain first:

```powershell
. .\scripts\activate-msvc.ps1
```

Then `cargo build --release` from inside the runtime you're working on. Don't run from the workspace root — each runtime is a self-contained Cargo crate.

For the example apps:

```powershell
cd examples\hello   # or examples\notes
bun install
bun run vite:build
bun build src/shell.ts --target=browser --format=esm --outdir dist
```

## Active development focus

**carbon-mini (`runtimes/mini/`)** is the long-bet — Phase 1A is JSX support + TypeScript types + `carbon dev` CLI + Tailwind plugin. See `../docs/paths/PATH_C_V2.md` for the architecture.

The other two backends (`runtimes/webview2/`, `runtimes/verso/`) are stable POCs; only touch them for bug fixes or to keep parity.

## Conventions

- New shared CLI tools go in `cli/src/*.ts`. Resolve binaries via `__dirname` so the path works regardless of cwd.
- New benchmarks extend `scripts/bench-runtime-v2.ps1`, never break backward compat with v1.
- New host imports for shell.ts go in the runtime's `shell.rs` (`runtimes/webview2/`, `runtimes/verso/`) or `main.rs` (`runtimes/mini/`). All three should expose the same symbol names where they overlap.
- Vendored binaries (bsdiff, zig-zstd) live in `tools/`. Don't add to `node_modules/` or shell out to system PATH.
- Scratch logs and build artifacts go to `target/` or are gitignored at the project root level (`/build*.log` etc).

## What NOT to do

- Don't add WebView2 to `runtimes/mini/` — the no-webview thesis is the whole point.
- Don't add Tauri or Electron deps anywhere.
- Don't reference paths outside `carbon-native/` (other than user-machine toolchain like `C:\Program Files\Microsoft Visual Studio\...` which `activate-msvc.ps1` handles).
- Don't recreate the upstream Electrobun directories (`package/`, `kitchen/`, etc.). They were removed deliberately.

## Reference

Full project docs at `../docs/` (one level up). Read order for new contributors:
1. `../docs/carbon/CARBON.md` — what we're building
2. `../docs/all-benchmarks/RESULTS.md` — measured comparisons
3. `../docs/paths/PATH_C_V2.md` — how the Skia backend works
4. `../docs/carbon/IMPLEMENTATION.md` — what's next

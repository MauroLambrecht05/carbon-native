# Recurring Pain Points

> Sourced from training knowledge of Tauri 2.x; verify against current docs before implementation.

This file collects issues that recur in bug trackers, forum threads, and migration retrospectives. Presented neutrally — every framework has trade-offs.

## WebView Fragmentation

Tauri uses the OS-provided webview, not a bundled Chromium. That keeps installer size small (5–15 MB vs 80–150 MB for Electron) but exposes apps to:

- **Windows: WebView2 (Chromium-based)** — generally well-aligned with desktop Chrome but lags by a few releases. Requires the WebView2 Runtime; controlled via `bundle.windows.webviewInstallMode`. Some enterprise machines block the auto-installer; `fixedRuntime` is the workaround at the cost of bundle size.
- **macOS: WKWebView** — Safari engine. Lags Chromium on web platform features (e.g. WebGPU, PWA features, certain media codecs). Service Workers and IndexedDB behave subtly differently.
- **Linux: `webkit2gtk` (4.1)** — distinct from Apple WebKit; depends on the host distro's package version. Some distros (Debian stable) lag significantly. Hardware acceleration through GTK is fragile; `WEBKIT_DISABLE_COMPOSITING_MODE=1` and `WEBKIT_DISABLE_DMABUF_RENDERER=1` are common workarounds for blank windows on NVIDIA / Wayland.

Cross-browser-style testing matrix becomes mandatory for non-trivial UIs.

## Linux WebKit DMABUF / NVIDIA

A widely-reported regression (`webkit2gtk` 2.42+) shows blank or black windows on NVIDIA proprietary drivers and on some Wayland sessions. Workarounds:

```
WEBKIT_DISABLE_DMABUF_RENDERER=1
WEBKIT_DISABLE_COMPOSITING_MODE=1
```

These are often hard-coded into AppImage `AppRun` scripts shipped by Tauri apps.

## Bundle / Installer Quirks

- **WiX 3 EOL anxiety** — WiX v3 is in maintenance mode; v4/v5 has a different toolchain. `tauri-bundler` still uses v3.
- **NSIS template extension is awkward** — customising install UX (custom pages, branded dialogs) requires writing NSIS script and pointing `bundle.windows.nsis.template`.
- **MSI per-machine only** — no per-user MSI. Per-user installs need NSIS.
- **Auto-downloaded toolchains** — WiX/NSIS download to `%LOCALAPPDATA%\tauri\` on first run; firewalled CI environments must pre-stage them or set `WIX_PATH`/`NSIS_PATH`.
- **AppImage updater** — replaces the running file in place; some launchers (e.g. AppImageLauncher's "integrate") can hold locks.
- **`.deb`/`.rpm` updates** — not handled by the Tauri updater; users rely on system package managers, which means a separate distribution channel (apt repo / `dnf` repo) per channel.

## Cross-Compilation Friction

Building for OS *X* requires running on OS *X*. Apple Silicon / Intel handles macOS-internal cross-builds, and Windows can target ARM64 with effort, but Linux ↔ Windows ↔ macOS each require their own native runner. CI cost grows with the matrix.

## Mobile is Newer

`tauri android` / `tauri ios` shipped with v2 (late 2024). Compared to React Native or Flutter:

- Plugin ecosystem (camera, BLE, sensors, in-app purchase) is much smaller.
- Hot reload exists for the webview but not for native code changes.
- Push notifications, background tasks, deep linking all require either first-party plugins or hand-written native code per OS.
- App Store / Play Store review experience matches any native submission — Tauri does not abstract that.

## ACL Migration Overhead (v1 → v2)

The capabilities/permissions model is more powerful but more verbose. Common stumbling blocks:

- Defaults are conservative; many built-in commands need explicit `core:webview:allow-create-webview`, `core:window:allow-set-size`, etc.
- `dialog`, `fs`, `shell` permissions are split across many fine-grained identifiers; getting a useful set assembled takes iteration.
- ACL errors at runtime surface as "command X not found" — confusing because the command exists, it's just not allowed.

`tauri migrate` handles 80% but leaves edge cases.

## IPC Performance

The JSON IPC bridge is fine for typical UI events but becomes a bottleneck for:

- Streaming binary (audio, video frames) — use `Channel` with `InvokeBody::Raw` or a custom URI scheme.
- High-frequency events (>1 kHz) — JSON serialisation dominates. Batching helps.
- Large file transfers — read/serve via `asset://` or a custom protocol rather than embedding bytes in `invoke` responses.

## Window/WebView Edge Cases

- **`transparent: true`** + **decorations: false** + custom titlebar combinations behave differently per OS. Window dragging requires the JS-side `tauri://drag-region` data attribute.
- **DPI changes** during runtime (moving windows between monitors) sometimes misreport size on Linux.
- **macOS fullscreen** uses native spaces; `setFullscreen(true)` triggers an animation that interferes with subsequent window operations for ~0.5s.

## Reasons Teams Migrate Away

Most-cited reasons in public retrospectives:

- **WebView inconsistency** — when the product UI must look identical on all OSes, teams sometimes return to Electron to get one Chromium everywhere.
- **Mature mobile needs** — projects that started on Tauri desktop and grew mobile ambitions sometimes pivot to React Native / Flutter when the plugin gap bites.
- **Enterprise Windows packaging** — strict MSI customisation (CustomActions, transforms, GPO deployment) eventually exceeds Tauri's WiX template surface.
- **Kernel/driver-level integration** — anything requiring native windows beyond the webview (video overlays, hardware capture cards) is doable but costly via plugins.

## Reasons Teams Stay or Migrate To Tauri

- **Installer size and memory footprint** — typically 5–15× smaller than Electron equivalents.
- **Rust backend** — type safety, performance, and the crates.io ecosystem.
- **Security model** — capability-scoped permissions are auditable in a way Electron's all-or-nothing renderer is not.
- **Single source for desktop + mobile** — once accepted in v2.

## Practical Mitigations Checklist

- Pin `webkit2gtk` version expectations in `bundle.linux.deb.depends`.
- Always set updater `timestampUrl` and a fallback endpoint.
- Use `tauri info` output as the first artifact in any bug report.
- Keep `capabilities/` files small and per-window; review them at every release.
- Test installers on a clean VM (no dev tools) — the WebView2 download path in particular only fails on machines that don't already have it.
- Build matrix in CI: at minimum `windows-latest`, `macos-latest` (aarch64), `macos-13` (x86_64), `ubuntu-22.04`. Adding `ubuntu-24.04` catches webkit2gtk-4.1 transitions early.

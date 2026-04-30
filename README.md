# carbon-native

A desktop-app framework that ships **a 1.5 MB native runtime + Solid JSX + a
plugin ABI** instead of a browser. Solid signals survive HMR. CLI dispatch is
20 ms. The whole binary fits in less RAM than Tauri's hello-world spends
booting.

```
┌──────────────────────────────────────────────────────────────────────┐
│  YOUR CODE        counter.tsx (Solid JSX, Tailwind classes)          │
├──────────────────────────────────────────────────────────────────────┤
│  CLI              carbon → cli/rust  (cache hit, ~20 ms)             │
│                          └─→ bun on cache miss (Babel → bun.build)   │
├──────────────────────────────────────────────────────────────────────┤
│  RUNTIME          carbon-mini.exe (Rust, ~1.5 MB)                    │
│                   tao + softbuffer + tiny-skia + Taffy + fontdue +   │
│                   rquickjs (QuickJS) + Solid universal renderer +    │
│                   plugin loader (libloading + C-ABI dispatcher)      │
├──────────────────────────────────────────────────────────────────────┤
│  NATIVE PLUGINS   audio.dll, image.dll, canvas.dll, … (Layer 2)      │
│  npm PACKAGES     solid-three-fiber, lodash, …          (Layer 3)    │
│  BUILD PLUGINS    carbon-vite-plugin-tailwind, -imports (Layer 4)    │
└──────────────────────────────────────────────────────────────────────┘
```

The runtime hosts the JS engine, the renderer, and the plugin host in one
process. There's no IPC, no WebView, no Node child. Plugins ship as
prebuilt native libraries and are loaded over a stable C-ABI when the app
starts. Pure-JS deps ride normal `bun install`. Build-time transforms run
once at bundle time, never at runtime.

## Quick start

Prerequisites: Bun 1.3+, Rust 1.95+, MSVC 14.40+ (Windows), GCC + libxkbcommon
(Linux), Xcode CLT (macOS).

```bash
# Scaffold a new app
carbon init my-app
cd my-app

# Run it (builds runtime + bundle if needed, opens window)
carbon dev

# Build for distribution
carbon build --release
```

What `carbon init` writes:

```
my-app/
├── carbon.toml          # backend, plugins, capability grants
├── src/
│   ├── shell.ts         # entry — calls mount(<App />)
│   └── App.tsx          # your Solid component tree
├── package.json         # for any pure-JS deps
└── plugins/             # native plugins (populated by `carbon add`)
```

## Where does X live?

The four-layer decision tree (full version in
[`docs/ARCHITECTURE_RULES.md`](docs/ARCHITECTURE_RULES.md)):

```
What's the new thing?
│
├── "Just JS, no native code"           → Layer 3 (npm package, `bun install`)
│
├── "JS + a build-time transform"       → Layer 4 (Babel/Vite plugin)
│
├── "JS + needs system-level native"    → Layer 2 (native plugin, `carbon add`)
│   (audio, GPU, file dialogs, http,
│    sqlite, clipboard, notifications)
│
└── "Truly fundamental UI primitive"    → Layer 1 (carbon-mini core)
    (window, layout, JSX intrinsic,
     JS engine; Layer 1 changes are
     exceptional and reviewed against
     the binary-size budget)
```

99% of new features are Layer 2, 3, or 4. The kernel binary stays small.

## Headline numbers (Windows 11, 2026-04-26)

| Metric | carbon-mini | tauri-hello | electron-hello |
|---|---:|---:|---:|
| Binary | **1.46 MB** | 3.98 MB | ~85 MB packed |
| Cold start (p50) | **205 ms** | 248 ms | ~500–900 ms |
| RSS | **18.6 MB** | 342 MB | 150–250 MB |
| Child processes | **0** | 6 | 4+ |
| HMR reload | **1.16 ms** + Solid signals preserved | ~80–250 ms (signals usually lost) | similar to Tauri |
| HMR rebundle (warm) | **95 ms** | Vite incremental | Vite incremental |
| CLI cold start | **19.8 ms** (Rust dispatcher) | seconds | seconds |
| Self-contained | **Yes** — no system runtime needed | needs WebView2 | bundles Chromium |

Full table, apples-to-apples breakdown, and "where Tauri still wins" in
[`docs/BENCHMARKS.md`](docs/BENCHMARKS.md).

## Status

**Working today (Windows-first, Linux/macOS in progress):**

- `carbon init` / `carbon dev` / `carbon build` end-to-end on the `mini`
  backend
- True in-process HMR with Solid signal preservation
- Per-file Babel cache (95 ms warm rebundle)
- Plugin loader: libloading + C-ABI, capability checks, lifecycle hooks
  (`register`, `before_reload`, `after_reload`, `before_paint`,
  `after_paint`, `on_resize`, `on_shutdown`)
- Built-in plugins extracted as Layer 2 packages: `carbon-audio`,
  `carbon-image`, `carbon-clipboard`
- Plugin SDK in Rust + Zig + raw C, `carbon plugin new/build/install`
- `webview2`, `verso`, `term` backends share the same `shell.js`

**In progress:**

- `carbon add <plugin>` — design done, implementation underway. See
  [`docs/PLUGIN_MARKETPLACE.md`](docs/PLUGIN_MARKETPLACE.md).
- Plugin attestation / sigstore verification on `carbon add`
- Built-in plugin migrations (canvas / GPU still partly baked into the
  runtime; lifting it via `before_paint`)

**Planned:**

- WASM plugins (Layer 2 alternative for cross-platform / sandboxed code)
- Curated plugin list / registry website (parallel to crates.io)
- macOS / Linux ARM64 first-class support

## Documentation

Start with [`docs/OVERVIEW.md`](docs/OVERVIEW.md) for the canonical "how it
all fits together" walkthrough. Then dip into:

- [`docs/ARCHITECTURE_RULES.md`](docs/ARCHITECTURE_RULES.md) — the four-layer rules + decision tree
- [`docs/BUILD_PLUGINS.md`](docs/BUILD_PLUGINS.md) — Layer 4 plugins, the `carbon:*` import chain
- [`docs/NATIVE_BINDINGS.md`](docs/NATIVE_BINDINGS.md) — what npm/native module patterns work
- [`docs/PLUGIN_LOADER.md`](docs/PLUGIN_LOADER.md) — runtime-side plugin loader
- [`docs/PLUGIN_AUTHOR_GUIDE.md`](docs/PLUGIN_AUTHOR_GUIDE.md) — writing a Layer 2 plugin
- [`docs/PLUGIN_MARKETPLACE.md`](docs/PLUGIN_MARKETPLACE.md) — distribution + `carbon add` design
- [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) — numbers vs Tauri / Electron
- [`docs/history/`](docs/history/) — phase-by-phase implementation records

The doc index is [`docs/README.md`](docs/README.md).

## Source layout

```
carbon-native/
├── README.md                   ← you are here
├── docs/                       curated docs + history/ archive
├── runtimes/
│   ├── mini/                   Layer 1 — kernel (~1.5 MB, default)
│   ├── webview2/               WebView2 backend (real DOM)
│   ├── verso/                  Servo-based DOM backend (no system WebView2)
│   ├── term/                   terminal-UI backend (ratatui surface)
│   └── core/                   shared host services
├── packages/
│   ├── mini-runtime/           Solid universal renderer for the mini backend
│   ├── carbon-sdk/             plugin SDK (Rust + Zig + C templates)
│   ├── carbon-audio/           Layer 2 audio plugin (cpal + FFT)
│   ├── carbon-image/           Layer 2 image plugin (image-rs)
│   ├── carbon-clipboard/       Layer 2 clipboard plugin
│   ├── carbon-fast-math/       Layer 3 — Rust replacements for hot three.js math
│   ├── carbon-three-renderer/  Layer 3 — three.js ↔ mini scene-walker
│   ├── carbon-term-runtime/    Layer 3 — ink-style runtime for the term backend
│   ├── carbon-vite-plugin-*/   Layer 4 — build-time plugins (imports, assets, dev, …)
│   └── vite-plugin-*/          Layer 4 — Tailwind extraction, transforms, ink shim
├── cli/
│   ├── rust/                   fast-path dispatcher (~20 ms cache hit)
│   └── src/                    cache-miss build orchestration (TS, runs under bun)
├── examples/                   hello, mini-counter, notes, audio-demo, image-viewer, canvas-demo, threejs-app, …
├── scripts/                    toolchain activation, bench harnesses
├── tools/                      vendored bsdiff + zstd
└── LICENSE                     MIT (carbon-native is a heavy modification of
                                Electrobun; upstream copyright preserved)
```

## See also

- The doc index: [`docs/README.md`](docs/README.md)
- The plugin SDK: [`packages/carbon-sdk/README.md`](packages/carbon-sdk/README.md)
- The CLI: [`cli/README.md`](cli/README.md)

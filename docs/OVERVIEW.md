# carbon-native — architecture overview

The canonical "how does the whole thing fit together" doc. Read this end-to-end
once; afterwards, the focused docs (`ARCHITECTURE_RULES.md`, `BUILD_PLUGINS.md`,
`NATIVE_BINDINGS.md`, `PLUGIN_LOADER.md`, `BENCHMARKS.md`,
`PLUGIN_MARKETPLACE.md`) drill into individual subsystems.

If you just need the rule for "where does this new feature belong?", skip to
`ARCHITECTURE_RULES.md`. If you want the contract a plugin is built against,
skip to `PLUGIN_AUTHOR_GUIDE.md` (or `packages/carbon-sdk/README.md`).

---

## 1. The 30-second mental model

Three layers of moving pieces, each one a thin shim over the next:

```
┌──────────────────────────────────────────────────────────────────────┐
│  YOUR CODE        counter.tsx (Solid TSX, JSX, Tailwind classes)     │
├──────────────────────────────────────────────────────────────────────┤
│  CLI (dispatch)   carbon → cli/rust/  (cache hit, ~20 ms)            │
│                            └─→ shells to bun on cache miss           │
│  CLI (build)      bun + babel-preset-solid + bun.build + bytecode    │
├──────────────────────────────────────────────────────────────────────┤
│  RUNTIME          carbon-mini.exe (Rust, ~1.5 MB)                    │
│                   tao + softbuffer + tiny-skia + Taffy + fontdue +   │
│                   rquickjs (QuickJS) + Solid universal renderer      │
│                   + plugin loader (libloading + C-ABI dispatcher)    │
├──────────────────────────────────────────────────────────────────────┤
│  NATIVE PLUGINS   audio.dll, image.dll, canvas.dll, …                │
│                   loaded at startup, lifecycle dispatched by runtime │
└──────────────────────────────────────────────────────────────────────┘
```

The CLI's only job is to turn `.tsx` files into a `bundle.qbc.zst` blob and
launch the runtime. The runtime's only job is to evaluate that blob, walk the
Solid render tree, rasterize to a window, and dispatch lifecycle hooks to any
plugins listed in the project's `[plugins]` block. There's no IPC, no WebView,
no Node.js process — JS lives inside the runtime's QuickJS context.

Everything else in the codebase fits one of four layers — see
`ARCHITECTURE_RULES.md` for the canonical breakdown.

---

## 2. The four layers in one example each

```
Layer 1  carbon-mini.exe         <view>, <text>, mount(), QuickJS
         (the kernel)            ~1.5 MB, no system runtime needed
                                 packages/mini-runtime/, runtimes/mini/

Layer 2  Native plugins          carbon-audio (.dll/.so/.dylib)
         (.dll/.so/.dylib)       declares capabilities, ships per platform
                                 packages/carbon-audio/, packages/carbon-image/

Layer 3  npm / pure-JS           solid-three-fiber, lodash, three.js (math)
         (bundled into qbc)      packages/solid-three-fiber/

Layer 4  Build / Babel / Vite    carbon-vite-plugin-tailwind, -imports, -dev
         (bundle-time only)      packages/vite-plugin-*, packages/carbon-vite-*
```

The decision tree (`ARCHITECTURE_RULES.md`) tells you which layer a new
feature belongs in. **99% of new features are Layer 2, 3, or 4.** Layer 1
changes are exceptional and reviewed against the binary-size budget.

---

## 3. Every component, what it does

### CLI side

| Component | Path | Purpose |
|---|---|---|
| `scripts/carbon{,.cmd}` | `scripts/` | Wrapper. Picks Rust binary > bun > compiled-bun fallback |
| Rust dispatcher | `cli/rust/` | Cache-hit fast path (~20 ms). Hashes project, checks cache, spawns runtime. Shells to bun on cache miss |
| `init` command | `cli/rust/src/commands/init.rs` + `cli/src/commands/init.ts` | Scaffolds a new project. Templates `include_str!`-embedded → ~3-5 ms internal. `--run` chains to `carbon dev` |
| `plugin` command | `cli/rust/src/commands/plugin.rs` | `carbon plugin new/build/install` for local plugin dev (see `PLUGIN_MARKETPLACE.md`) |
| TS CLI | `cli/src/` | Cache-miss path. Argparse, build pipeline orchestration |
| Build pipeline | `cli/src/build-pipeline.ts` | Runs Babel (carbon-tailwind + carbon-transforms, then preset-solid universal) and `Bun.build`. Replaced Vite |
| Carbon-tailwind plugin | `packages/vite-plugin-tailwind/src/babel.ts` | Extracts Tailwind classes from JSX, emits CSS-as-style-objects |
| Carbon-transforms plugin | `packages/vite-plugin-carbon-transforms/src/babel.ts` | Project-specific JSX/AST passes (e.g. dev-only attributes) |
| Bytecode compiler | runtime binary itself, invoked via `--compile-bundle` | Emits QuickJS `.qbc` and lz4-compresses to `.qbc.zst` |
| Cache layer | `cli/src/cache.ts` + `cli/rust/src/cache.rs` | sha256 over tracked files + runtime mtime + CLI fingerprint. Both CLIs read/write the same `.carbon-cache.json` |

The full build-time plugin chain (and the order plugins run in) is in
`BUILD_PLUGINS.md`.

### Runtime side (mini backend)

| Component | Crate / file | Purpose |
|---|---|---|
| Window + event loop | `tao` | Cross-platform window, input events |
| Pixel surface | `softbuffer` | Zero-copy framebuffer, no GPU dependency |
| Rasterizer | `tiny-skia` | Pure-Rust 2D drawing (paths, gradients, blends) |
| Layout | `Taffy` | Flexbox + grid layout solver |
| Fonts | `fontdue` | Glyph rasterizer; we ship a pre-subset Roboto-Latin TTF |
| JS engine | `rquickjs` (QuickJS-NG) | Embeds QuickJS, exposes runtime APIs to JS |
| Solid renderer | `packages/mini-runtime/src/index.ts` | Solid `createRenderer` impl with custom intrinsics (`<view>`, `<text>`, `<button>`) |
| Scene graph | `runtimes/mini/src/scene.rs` | Bridge between Solid's render tree and tiny-skia/Taffy |
| HMR watcher | `runtimes/mini/src/main.rs` | (`--dev` only) 100 ms poll on bundle file, fires `UserEvent::ReloadBundle` |
| Plugin loader | `runtimes/mini/src/plugin_loader.rs` | `libloading` + C-ABI dispatcher; resolves paths, validates manifests, dispatches lifecycle hooks |
| Host exports | `runtimes/mini/src/host_exports.rs` | `carbon_js_*` symbols plugins call into to install JS globals |

### Other backends (kept for portability)

| Backend | Where the JS runs | When to use |
|---|---|---|
| `mini` (default) | QuickJS in-process | Smallest binary, fastest startup, no system deps |
| `webview2` | System WebView2 (Edge Chromium) | Full HTML/CSS/JS, system-native rendering |
| `verso` | Servo's Verso engine | Full-fat Rust browser engine, no Edge dependency |
| `term` | QuickJS in-process, ratatui surface | Terminal apps, ink-style ergonomics |

---

## 4. What happens when you run `carbon dev`

```
$ carbon dev examples/mini-counter
   │
   ▼
1. scripts/carbon picks cli/rust/target/release/carbon.exe (~10 ms launch)
   │
   ▼
2. Rust CLI parses args, reads carbon.toml → backend = "mini", bytecode = true
   │
   ▼
3. compute_cache_key():
     sha256( tracked_source_files + runtime_mtime + cli_fingerprint + backend + bytecode )
   │
   ▼ ┌─ cache HIT (key matches .carbon-cache.json)
   │ │   skip build entirely (~5 ms)
   │ └─ cache MISS
   │     Rust shells out to: bun cli/src/index.ts build --force <projectDir>
   │       │
   │       ▼
   │     Babel pass 1  (~200 ms)  — carbon-tailwind + carbon-transforms
   │     Babel pass 2  (~250 ms)  — babel-preset-solid universal mode
   │     Bun.build     (~150 ms)  — bundle, minify → dist/bundle.js
   │     bytecode      (~140 ms)  — runtime binary --compile-bundle → dist/bundle.qbc.zst
   │     write cache key + artifact list to .carbon-cache.json
   │
   ▼
4. Spawn carbon-mini.exe <projectDir> --dev
   │
   ▼
5. Runtime startup:
     - tao creates window (hidden), softbuffer creates surface
     - rquickjs creates QuickJS context, exposes runtime APIs
     - install __carbon_on_event JS dispatcher; install host exports
     - PluginRegistry::load_from_config() reads carbon.toml [plugins],
       resolves <project>/plugins/<name>.<ext>, validates ABI version
       and capability grants, calls each plugin's carbon_plugin_register()
     - read dist/bundle.qbc.zst → lz4 decode → JS_ReadObject → JS_EvalFunction
     - first frame: Taffy lays out, tiny-skia rasterizes, ShowWindowAsync (~105 ms cold)
     - --dev mode: spawn 100ms-poll watcher on dist/bundle.qbc.zst
   │
   ▼
6. CLI's own watcher (notify, in cli/rust/src/commands/dev.rs) tracks the project tree:
     - on file change → debounce 150 ms → re-hash → if key changed, shell to bun for rebuild
     - rebuild writes new dist/bundle.qbc.zst
     - runtime watcher detects the file change (200 ms debounce on stable-state)
     - dispatch_before_reload() → all plugins notified
     - eval globalThis.__cm_hmr_reset() → re-eval bundle in same QuickJS context → request_redraw
     - dispatch_after_reload() → plugins re-install their globals
     - Solid signal values survive via createPersistentSignal's globalThis.__hmr_state Map
```

---

## 5. The HMR loop in detail

This is the most clever part. Once `carbon dev` is running, the runtime stays
alive forever. Edits flow like this:

```
EDIT    save counter.tsx
  │
  │ ~50 ms    CLI watcher debounce (was 150 ms)
  ▼
REBUILD bun + babel + Bun.build + bytecode
        ~95 ms warm-cache (was 736 ms)
  │     writes dist/bundle.qbc.zst
  ▼
DETECT  runtime polling watcher sees mtime change (~100 ms latency)
  │
  │ ~80 ms    stable-state debounce (was 200 ms)
  ▼
RELOAD  in-process, ~1.16 ms total:
        1. PostMessage UserEvent::ReloadBundle to event loop
        2. dispatch_before_reload(): every loaded plugin's
           carbon_plugin_before_reload(app) runs
        3. JS: globalThis.__cm_hmr_reset()    — dispose Solid owner tree, clear handlers, drop rootNode
        4. Rust: Scene::reset_for_hmr()       — clear scene graph, keep window + ctx
        5. JS: re-read .qbc.zst → lz4 → JS_ReadObject → JS_EvalFunction
              The new bundle hits createPersistentSignal which restores values from globalThis.__hmr_state
        6. dispatch_after_reload(): plugins re-install any globals the
           bundle re-eval clobbered (e.g., AudioContext, ImageDecoder)
        7. Rust: window.request_redraw()      — tao paints the new tree
```

**Why signals survive:** The QuickJS context is the SAME between reloads. Only
the Solid owner tree gets disposed. `globalThis.__hmr_state` is a `Map`
literally in the JS heap that persists across re-evals. `createPersistentSignal(key, init)`
checks the map on creation and uses the stored value if present. End result:
edit your code, count stays at 5.

**Why plugin globals survive:** Plugins implement `after_reload` and re-install
the JS globals they need (AudioContext class, ImageDecoder class, etc.). If a
plugin doesn't implement `after_reload`, the bundle re-eval will clobber its
globals. This is the contract. See `PLUGIN_LOADER.md` for the full lifecycle
hook table.

---

## 6. Plugin lifecycle (Layer 2)

The runtime calls the following hooks on every loaded plugin DLL. Each one is
optional — plugins opt in via the `carbon_plugin!` macro in the Rust SDK or by
exporting the named C function directly:

| Hook              | When fired                                               |
|-------------------|----------------------------------------------------------|
| `register`        | Once, after the bundle has been evaluated. Plugins typically install JS globals here. |
| `before_reload`   | At HMR, before `__cm_hmr_reset` (chance to checkpoint state) |
| `after_reload`    | At HMR, after the bundle has been re-eval'd (chance to re-install globals) |
| `before_paint`    | Each frame, before tiny-skia paints (e.g., GPU canvas blit) |
| `after_paint`     | Each frame, after `buffer.present()`                      |
| `on_resize`       | Each `WindowEvent::Resized`. `app.window_width/height` are updated first. |
| `on_shutdown`     | At `WindowEvent::CloseRequested`, before plugin DLLs are unloaded. |

Plugins push events back into JS via `app->push_event(name, json_payload)`,
which routes through the tao `EventLoopProxy` and lands as
`globalThis.__carbon_on_event(name, payload)` on the JS thread. The full ABI
contract lives in `packages/carbon-sdk/include/carbon_plugin.h`; see
`PLUGIN_LOADER.md` for the host-side details.

---

## 7. Performance: where time goes

### Cold start (window-visible from process spawn)

| Phase | Time |
|---|---:|
| Process spawn + binary load | ~30 ms (Defender scan dominates) |
| QuickJS context init + host exports | ~15 ms |
| Plugin loader: dlopen + manifest validate (per plugin) | ~3–8 ms |
| Bundle decompress + JS_ReadObject + eval | ~30 ms |
| Plugin `register` hooks | varies (audio: ~15 ms cpal stream init, image: ~1 ms) |
| Taffy layout + tiny-skia rasterize | ~10 ms |
| `ShowWindowAsync` + first WM_PAINT | ~40–50 ms |
| **Total cold p50** | **~191 ms** (no plugins), **~205 ms** (with audio + image) |

See `BENCHMARKS.md` for the full table.

### Build pipeline (warm cache, single-file edit)

| Stage | Warm |
|---|---:|
| Babel (per-file cache) | ~5 ms |
| Bun.build | ~17 ms |
| Bytecode + lz4 | ~70 ms |
| **Total in-pipeline rebundle** | **~95 ms** |

### Frame loop (steady state)

`carbon-mini` requests redraws on demand (no continuous frame loop). When a
Solid signal changes, the renderer enqueues `request_redraw()`, tao paints
once, idle. CPU at idle: 0% measured, vs 0.21% for Tauri-hello.

---

## 8. Comparison vs Tauri / Electron

Cross-stack benchmark on Windows 11, 5 iterations each, 10 s observation
window per iteration.

| Metric | carbon-mini | carbon-webview2 | tauri-hello | electron-hello |
|---|---:|---:|---:|---:|
| Binary | **1.46 MB** | 2.27 MB | 3.98 MB | ~85 MB packed |
| Cold p50 | **205 ms** | 258 ms | 248 ms | ~500–900 ms |
| RSS | **18.6 MB** | 307 MB | 342 MB | 150–250 MB |
| Child procs | **0** | 6 | 6 | 4+ |
| Idle CPU | **0%** | 0.019% | 0.21% | varies |
| HMR reload | **1.16 ms** + signals preserved | n/a | ~80–250 ms (signals usually lost) | similar to Tauri |
| HMR rebundle (warm) | **95 ms** | n/a | Vite incremental | Vite incremental |
| CLI cold start | **19.8 ms** (Rust dispatch) | same | seconds (`cargo tauri dev`) | seconds |
| Self-contained (no system runtime) | **Yes** | needs WebView2 | needs WebView2 | bundled Chromium |

The full table (and the apples-to-apples carbon-webview2 vs Tauri row) is in
`BENCHMARKS.md`. For "where Tauri still wins" (ecosystem, mobile, mature
plugin surface, DOM compat) see the same doc.

---

## 9. Two backends, one source

The same `shell.js` and `carbon.toml` runs on either backend. Backend choice
is per-app in `carbon.toml [build] backend = "mini"` (default) or `"webview2"`.

- **`mini`**: tiny-skia + Taffy, no DOM, custom Solid intrinsics. Fastest /
  smallest. Doesn't support arbitrary DOM APIs (`document.querySelector`,
  full event-bubbling, contenteditable). For dashboards, launchers, settings
  panels, status-bar apps, devtools.
- **`webview2`**: real DOM via Edge Chromium. Full Web API surface, any web
  framework. ~150× more memory than mini, but the only choice if you need a
  complex SPA, third-party DOM libraries, or browser-specific features.
- **`verso`** (experimental): Servo-based real DOM with no system WebView2
  dependency. Lower RSS than webview2, larger binary (~30 MB total deploy).
- **`term`**: terminal apps via ratatui surface, same QuickJS engine and
  ink-style ergonomics. Useful for CLIs that want Solid-shaped components.

---

## See also

- `ARCHITECTURE_RULES.md` — the four-layer rules and decision tree
- `BUILD_PLUGINS.md` — Layer 4 plugins (build-time chain)
- `NATIVE_BINDINGS.md` — what npm/native patterns work in QuickJS
- `PLUGIN_LOADER.md` — the runtime loader, capability checks, troubleshooting
- `PLUGIN_AUTHOR_GUIDE.md` — writing a Layer 2 plugin (Rust / Zig / C)
- `PLUGIN_MARKETPLACE.md` — how plugins get distributed and installed
- `BENCHMARKS.md` — full numbers vs Tauri / Electron / Electrobun
- `history/` — phase-by-phase implementation records

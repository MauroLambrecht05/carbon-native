# Carbon ↔ Tauri 2.x Feature Mapping

Use this as a checklist when scoping v1. "Status" is what Carbon needs to be at v1 GA.

| Tauri 2.x | Carbon equivalent | v1 status | Notes / differences |
|---|---|---|---|
| `tauri init` | `carbon create` | Missing — build | Carbon's also handles plugin scaffolding via `--with-plugin`. |
| `tauri dev` | `carbon dev` | Missing — build | Carbon adds DSL pre-pass and `plugin.toml → .d.ts` step. |
| `tauri build` | `carbon build` | Missing — build | Same shape, different bundler internals (no Wry). |
| `tauri info` | `carbon info` | Missing — build | Adds engine ABI version, plugin lockfile status. |
| `tauri icon` | `carbon icon` | Missing — build | Identical UX; in-process via `image`/`ico`/`icns` crates. |
| `tauri signer generate/sign` | `carbon signer generate/sign/verify` | Missing — build | Both Ed25519 + minisign-compatible. Carbon adds `verify`. |
| `tauri migrate` | `carbon migrate` | Missing — build | Carbon's also covers DSL syntax migration, not just config. |
| `tauri plugin new/init/add` | `carbon plugin create/add` | Missing — build | Carbon decouples create from init (fewer subcommands). |
| `tauri add <integration>` | `carbon plugin add <name>` | Missing — build | Tauri's `add` is a sugar wrapper; Carbon collapses into `plugin add`. |
| `tauri android/ios init/dev/build` | none | **Out of scope for v1** | Mobile is post-v1 at minimum. See ecosystem doc. |
| `tauri bundle` | `carbon bundle` | Missing — build | Carbon's bundler is in-tree (`carbon-bundler` crate). |
| `tauri.conf.json` | `carbon.config.ts` | Has — extend | TS instead of JSON; evaluated via Node sidecar; Zod-style validation. |
| Wry (per-OS webview wrapper) | Skia-based engine | **Different** | Carbon does NOT use webviews. Engine is a single Skia surface per window. |
| Frontend bundler integration (Vite) | esbuild + Babel pipeline | Missing — build | Carbon owns the bundler call; no separate dev server. |
| Cargo workspace | Cargo workspace | Has | Same. |
| `tauri-bundler` crate | `carbon-bundler` crate | Missing — build | Same external tool dependencies (WiX, NSIS, hdiutil, dpkg, rpmbuild, appimagetool). |
| MSI (WiX) | MSI (WiX) | Missing — build | Same external. WiX 4.x. |
| NSIS | NSIS | Missing — build | Same. |
| DMG (`create-dmg` + codesign) | DMG (hdiutil + codesign) | Missing — build | Carbon avoids `create-dmg` Bash dep, drives `hdiutil` directly. |
| `.app` bundle | `.app` bundle | Missing — build | Same Info.plist machinery. |
| `.deb` (dpkg-deb) | `.deb` | Missing — build | Same. |
| `.rpm` (rpmbuild) | `.rpm` | Missing — build | Same. |
| AppImage (appimagetool) | AppImage | Missing — build | Same; Carbon also emits zsync sidecars by default. |
| Updater bundle (`.tar.gz` + `.sig`) | Updater bundle | Missing — build | Same format. |
| `tauri-plugin-updater` | `carbon-updater` (built-in) | Missing — build | Same Ed25519 manifest model; Carbon ships it as part of the runtime, not a plugin. |
| Auto-updater channels | Channels (`stable`/`beta`/`nightly`) | Missing — build | Carbon adds `--rollout N` percentage gating. |
| Code signing on Windows (Authenticode) | Authenticode | Missing — build | Same flow; `signCommand` config supports cloud HSMs. |
| Code signing on macOS (codesign + notarytool) | codesign + notarytool | Missing — build | Same flow; Carbon orchestrates the wait/staple loop. |
| GPG signing on Linux | GPG signing | Missing — build | Same; optional. |
| Capabilities v2 (capability files + permissions YAML) | `@needs` decorator + `carbon.permissions.lock` | Partial — `@needs` is spec'd, runtime enforcement and lock generation missing. | Carbon's syntax is per-call (decorator) not per-window. Compiles to a permission union; runtime checks structured tokens, not strings. |
| Plugin permissions YAML | Permissions baked into `plugin.toml` | Different — build | Carbon collapses to one file per plugin; capabilities derived. |
| Plugin Rust crate + JS package | Plugin Rust/Zig crate + auto-generated JS bindings | Different — build | Carbon's JS bindings are derived from `plugin.toml`, not hand-written. |
| `invoke()` IPC | `native fn` typed wrapper | Different — build | Carbon's IPC is statically typed (DSL); same wire format under the hood. |
| Channels | Reactive `native signal` | Different — build | Char's reactivity bridges automatically; no manual `listen`. |
| Events (`emit`/`listen`) | `on plugin.event { }` | Different — build | Same wire shape; DSL syntax sugar. |
| Custom protocol handlers | Asset/scheme handlers in engine | Missing — build | Same conceptual surface, used for `asset:` URLs. |
| Sidecar binaries (`externalBin`) | Sidecars in `carbon.config.ts` | Missing — build | Same shape, target-suffix resolution. |
| System tray | Tray API in engine | Missing — build | Native (per-OS) — same as Tauri. |
| Menu bar | Menu API in engine | Missing — build | Same. |
| Multi-window | Multi-window | Missing — build | Carbon plans a window-aware file-router (see ecosystem 07). Tauri has multi-window but no convention. |
| Splash screen | Splash window | Missing — build | First Skia frame is fast enough that splash is often unnecessary; opt-in. |
| Mobile plugins (Kotlin/Swift) | none | Out of scope v1 | Mobile is post-v1. |
| WebView devtools (Chrome DevTools) | `carbon dev --inspect` (custom protocol) | Missing — build | Carbon owns the protocol (CDP-shaped). See ecosystem 01. |
| Tauri CLI completions | `carbon completions <shell>` | Missing — build | `clap_complete` boilerplate. |
| Tauri's `bundle.identifier` | `carbon.config.ts → identifier` | Has — surface | Same shape (`com.example.MyApp`). |
| `productName`, `version` | Same | Has — surface | Same. |
| `windows[]`, `webviewInstallMode` | `windows[]`, `engineInstallMode` | Missing — build | Carbon's "engine" is the analog of Tauri's webview install. |
| Per-platform overrides (`platform.macOS.*`) | Per-platform overrides | Missing — build | Same shape under `platform.{darwin,windows,linux}`. |
| `npm`/`pnpm` integration | `pnpm`/`bun`/`npm`/`yarn` integration | Has | Carbon uses pnpm by default but accepts the others. |

## Things Carbon has that Tauri doesn't

- The DSL (`native fn`, `native signal`, `draw`, `on`, `@needs`, `using`, `worker fn`, `asset()`).
- Static permission collection from source code (no hand-written capability files needed for the common case).
- Skia-direct rendering (no per-OS webview fragmentation).
- Zig plugin SDK alongside Rust.
- Typed FFI by construction (no stringly-typed `invoke`).

## Things Tauri has that Carbon won't ship at v1

- Mobile (Android, iOS).
- Webview-based UI (irrelevant by design).
- The npm-style integrations catalogue (`tauri add stronghold`, `tauri add localhost`, etc.) — Carbon will grow this organically post-v1.
- Mature WiX and NSIS templates for complex installer scenarios. Carbon will start with sane defaults and accept overrides via `carbon.config.ts → bundle.windows.{wixTemplate,nsisTemplate}`.

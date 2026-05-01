# Build and Bundle Pipeline

> Sourced from training knowledge of Tauri 2.x; verify against current docs before implementation.

Canonical references:
- https://v2.tauri.app/distribute/
- https://v2.tauri.app/distribute/windows-installer/
- https://v2.tauri.app/distribute/dmg/
- https://v2.tauri.app/distribute/debian/
- https://v2.tauri.app/distribute/appimage/
- https://v2.tauri.app/distribute/rpm/

## End-to-End Pipeline

`tauri build` executes the following ordered stages:

1. **Frontend bundle**
   - Spawns `build.beforeBuildCommand` (e.g. `npm run build`).
   - Expects output at `build.frontendDist` (relative to `src-tauri/`).
   - If `frontendDist` is a remote URL, no embed step (used for "thin client" mode).

2. **Asset embed (`tauri-build`)**
   - `build.rs` calls `tauri_build::build()`.
   - At compile time, `tauri-codegen` reads `tauri.conf.json`, hashes the frontend, and emits Rust constants embedding the assets via `include_dir!`-style macros (gated by the `custom-protocol` feature in release).
   - Generates ACL schemas under `src-tauri/gen/schemas/` and validates capability files.

3. **`cargo build --release`**
   - Compiles the binary linking against `webview2-com` (Windows), `WebKit` (macOS), or `webkit2gtk-4.1` (Linux).
   - With `custom-protocol` feature: assets are served via `tauri://` / `asset://` custom protocol from memory.
   - Without it (dev): assets are fetched from `devUrl`.

4. **`tauri-bundler`**
   - Reads `bundle.targets` and the per-OS sub-config.
   - Produces installers under `target/<triple>/release/bundle/<format>/`.
   - Optionally signs and produces updater artifacts.

5. **Updater artifact generation** (if `bundle.createUpdaterArtifacts: true`)
   - Wraps the primary installer in a `.tar.gz` (Linux/macOS) or `.zip` (Windows MSI/NSIS) and signs it with the updater ed25519 key (`TAURI_SIGNING_PRIVATE_KEY`).
   - Emits `<artifact>.sig` next to the bundle.

## Output Layout

```
src-tauri/target/<triple>/release/
├── <binary>[.exe]                 # Raw executable
└── bundle/
    ├── msi/    Carbon_1.2.3_x64_en-US.msi   [.zip + .sig if updater]
    ├── nsis/   Carbon_1.2.3_x64-setup.exe   [.zip + .sig]
    ├── dmg/    Carbon_1.2.3_aarch64.dmg
    ├── macos/  Carbon.app/                  [tar.gz + .sig]
    ├── deb/    carbon_1.2.3_amd64.deb
    ├── rpm/    carbon-1.2.3-1.x86_64.rpm
    └── appimage/ carbon_1.2.3_amd64.AppImage [tar.gz + .sig]
```

## Per-OS Installer Formats

### Windows

- **MSI** — built via [WiX Toolset v3](https://wixtoolset.org/) (`candle.exe` + `light.exe`). Tauri downloads WiX automatically into `%LOCALAPPDATA%\tauri\WixTools` on first build. Customisable through `bundle.windows.wix` (template, fragments, banners, dialog image, license RTF). Per-machine install only.
- **NSIS** — built via [NSIS](https://nsis.sourceforge.io/) (`makensis`). Auto-downloaded into `%LOCALAPPDATA%\tauri\NSIS`. Supports `currentUser`, `perMachine`, or `both` install modes (the `both` mode emits a runtime user prompt). Smaller and more flexible than MSI for non-enterprise distribution.
- **WebView2 runtime** — controlled by `bundle.windows.webviewInstallMode`:
  - `skip` — assume present
  - `embedBootstrapper` — ship online bootstrapper inside the installer
  - `downloadBootstrapper` — installer downloads at install time (default)
  - `fixedRuntime` — ship the entire fixed-version runtime (~120 MB)
  - `offlineInstaller` — ship offline EXE bootstrapper

### macOS

- **`.app`** — assembled directly by `tauri-bundler` (no external tool). Contains `Contents/{MacOS,Resources,Info.plist,Frameworks}`.
- **`.dmg`** — built via `create-dmg` (bundled). Uses `bundle.macOS.dmg` for window layout and background.
- Universal binary: `--target universal-apple-darwin` produces a fat binary by lipo-merging x86_64 and aarch64 builds.

### Linux

- **`.deb`** — produced by `tauri-bundler` directly (no `dpkg-deb` required at build time, but the resulting package is `dpkg`-installable). Pre/post install/remove maintainer scripts via `bundle.linux.deb.{preInstallScript,postInstallScript,...}`.
- **`.rpm`** — produced via the `rpm` Rust crate (no `rpmbuild` needed). Configured via `bundle.linux.rpm`.
- **`.AppImage`** — assembled by Tauri using a downloaded `appimagetool` AppRun template. Bundles `libwebkit2gtk-4.1` and friends if `bundleMediaFramework` is true (which significantly inflates size, ~150 MB+).
- **No Flatpak / Snap** — not first-class targets in `tauri-bundler`; community recipes exist.

### Mobile

- **Android** — `tauri android build` invokes Gradle; outputs `.apk` and/or `.aab` under `gen/android/app/build/outputs/`. Signing uses standard Android keystore (`signingConfigs` in `build.gradle.kts`).
- **iOS** — `tauri ios build` invokes `xcodebuild`; outputs `.ipa`. Signing/provisioning via the Xcode project under `gen/apple/`.

### Updater Bundle

For each platform, when `bundle.targets` includes `updater` (or `createUpdaterArtifacts: true` is set), Tauri repackages the primary installer:

| OS | Source artifact | Updater artifact |
|---|---|---|
| Windows MSI | `.msi` | `.msi.zip` + `.msi.zip.sig` |
| Windows NSIS | `-setup.exe` | `-setup.nsis.zip` + `.sig` |
| macOS `.app` | `Carbon.app` | `Carbon.app.tar.gz` + `.sig` |
| Linux AppImage | `.AppImage` | `.AppImage.tar.gz` + `.sig` |

`.deb` and `.rpm` are not directly updatable through the plugin — those rely on the system package manager.

## External Tools Summary

| Tool | Purpose | Auto-fetched? |
|---|---|---|
| WiX v3 (`candle`, `light`) | MSI build | yes (Windows) |
| NSIS (`makensis`) | NSIS installer | yes (Windows) |
| `signtool.exe` | Authenticode signing | no — needs Windows SDK |
| `create-dmg` | DMG layout | bundled |
| `codesign`, `notarytool`, `stapler` | macOS signing/notarization | shipped with Xcode |
| `dpkg` | Not required at build, only at install | n/a |
| `rpmbuild` | Not required (Rust impl) | n/a |
| `appimagetool` | AppImage assembly | yes (Linux) |
| Gradle, Android SDK/NDK | Android | manual install |
| Xcode | iOS | manual install |

## Cross-Compilation Notes

Cross-compiling Tauri apps is **not** generally supported (WebView frameworks differ per OS). Recommended approach: build natively on each OS (matrix CI). Exceptions:

- macOS x86_64 ↔ aarch64 cross-compilation works on Apple Silicon hosts.
- Linux x86_64 ↔ aarch64 via `cross` works for `.deb`/`.AppImage` but requires the right `webkit2gtk` sysroot.
- Windows: x86_64 → aarch64 builds work via MSVC if the ARM64 WebView2 SDK is present.

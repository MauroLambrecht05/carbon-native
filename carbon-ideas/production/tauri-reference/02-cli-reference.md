# Tauri CLI Reference

> Sourced from training knowledge of Tauri 2.x; verify against current docs before implementation.

Canonical reference: https://v2.tauri.app/reference/cli/

The `tauri` CLI is delivered as `@tauri-apps/cli` (Node) and as the `tauri-cli` Cargo crate (`cargo install tauri-cli --version "^2"` exposes `cargo tauri`). All subcommands accept `-h/--help`, `-v/--verbose` (repeatable), and `--ci` (non-interactive).

## `tauri init`

Scaffold `src-tauri/` inside an existing frontend project.

Flags:
- `-f, --force` — overwrite existing files
- `-l, --log` / `--no-log`
- `-d, --directory <path>` — output dir (default: cwd)
- `-t, --tauri-path <path>` — local Tauri repo (for monorepo dev)
- `-A, --app-name <name>`
- `-W, --window-title <title>`
- `--frontend-dist <path>` — relative path from `src-tauri/` to built assets
- `--dev-url <url>` — frontend dev server URL
- `--before-dev-command <cmd>`
- `--before-build-command <cmd>`
- `--identifier <reverse.dns.id>`

Produces: `src-tauri/` with `Cargo.toml`, `tauri.conf.json`, `build.rs`, `src/main.rs`, `src/lib.rs`, `capabilities/default.json`, default `icons/`.

## `tauri dev`

Run the app with hot reload. Spawns `beforeDevCommand`, waits for `devUrl`, then `cargo run`.

Flags:
- `-r, --runner <bin>` — alt cargo (e.g. `cross`)
- `-t, --target <triple>`
- `-f, --features <list>`
- `-e, --exit-on-panic`
- `--release` — run release-optimised dev
- `--no-watch` — disable Rust file watcher
- `--no-dev-server-wait`
- `--no-dev-server`
- `--port <n>` — built-in dev server port (when no `devUrl`)
- `-c, --config <path|json>` — extra config layer
- `-- <cargo args>` — pass-through after `--`

## `tauri build`

Compile release binary and produce installers.

Flags:
- `-r, --runner <bin>`
- `-t, --target <triple>` — e.g. `x86_64-pc-windows-msvc`, `aarch64-apple-darwin`, `universal-apple-darwin`
- `-f, --features <list>`
- `-d, --debug` — debug-mode build but bundled
- `-b, --bundles <list>` — `app,dmg,msi,nsis,deb,rpm,appimage,updater` or `none`
- `--no-bundle`
- `-c, --config <path|json>`
- `--ci`
- `-- <cargo args>`

Produces: `src-tauri/target/<triple>/release/<bin>` and `src-tauri/target/<triple>/release/bundle/<format>/...`

## `tauri info`

Print environment diagnostics: OS, WebView version, Node, npm, Rust toolchain, installed Tauri crates/CLI versions, frontend framework detection. Use as the first step in any bug report.

Flags: `--interactive`.

## `tauri icon`

Generate all icon variants from a single source PNG.

Usage: `tauri icon <input.png>`

Flags:
- `-o, --output <dir>` (default `src-tauri/icons`)
- `-p, --png <sizes>` — extra PNG sizes
- `--ios-color <#hex>` — iOS background colour

Produces: `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.icns`, `icon.ico`, Windows Store `Square*Logo.png`, Android `mipmap-*` density assets, iOS `AppIcon.appiconset`.

## `tauri signer generate`

Generate an updater ed25519 keypair.

Flags:
- `-w, --write-keys <dir>` — write `*.key` (private) and `*.key.pub` to disk
- `-p, --password <str>` — encrypt private key (recommended)
- `-f, --force`
- `--ci`

Produces: `<name>.key` (private, base64), `<name>.key.pub` (public, base64). The public key goes into `plugins.updater.pubkey`.

## `tauri signer sign`

Sign an updater artifact.

Flags:
- `-k, --private-key <path|content>` (or env `TAURI_SIGNING_PRIVATE_KEY`)
- `-p, --password <str>` (or `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`)
- `-f, --file <path>` — artifact to sign

Produces: `<file>.sig` (base64) used in the updater manifest's `signature` field.

## `tauri migrate`

Upgrade a v1 project to v2: rewrites `tauri.conf.json` (allowlist → capabilities), bumps Cargo deps, registers default plugins, generates `capabilities/migrated.json`. Idempotent but make a git commit first.

## `tauri plugin new <name>`

Scaffold a **standalone** plugin crate (separate repo).

Flags: `-d, --directory`, `--no-api` (skip JS package), `--author`.

## `tauri plugin init <name>`

Scaffold a plugin **inside** the current project (for in-tree plugins).

## `tauri plugin add <name>`

Add an official `tauri-plugin-*` to the project: edits `Cargo.toml`, runs `npm install @tauri-apps/plugin-<name>`, registers `.plugin(tauri_plugin_<name>::init())` in `lib.rs`, adds default permissions to `capabilities/default.json`.

Flags: `--tag`, `--rev`, `--branch`, `--no-fmt`.

## `tauri add <name>`

Alias for `tauri plugin add` for first-party plugins (shell, fs, dialog, http, notification, os, process, updater, store, sql, log, clipboard-manager, global-shortcut, window-state, single-instance, websocket, deep-link, autostart, positioner, stronghold, biometric, barcode-scanner, nfc, haptics, cli, upload).

## `tauri android init`

Generate `src-tauri/gen/android/` (Gradle/Android Studio project). Requires `ANDROID_HOME`, `NDK_HOME`, `JAVA_HOME`.

Flags: `--ci`, `--skip-targets-install`.

## `tauri android dev`

Build + run on emulator/device. Flags: `--device <id>`, `--emulator <name>`, `--open` (open Android Studio), `--host`, `--port`, `--force-ip-prompt`, `-t,--target <list>`, `-f,--features`, `-c,--config`.

## `tauri android build`

Produce `.apk` / `.aab`. Flags: `--apk`, `--aab`, `--debug`, `--split-per-abi`, `-t,--target <list>` (`aarch64`, `armv7`, `i686`, `x86_64`), `-f,--features`, `-c,--config`, `--ci`. Output under `src-tauri/gen/android/app/build/outputs/`.

## `tauri ios init`

Generate `src-tauri/gen/apple/` (Xcode project). macOS-only. Requires Xcode + `xcrun`.

## `tauri ios dev`

Run on simulator/device. Flags: `--device <id>`, `--open` (open Xcode), `--host`, `--port`, `--force-ip-prompt`, `-f,--features`, `-c,--config`.

## `tauri ios build`

Produce `.ipa`. Flags: `--export-method <appstore|debugging|releasetesting|developerid|ad-hoc|enterprise>`, `--debug`, `-t,--target <list>` (`aarch64`, `aarch64-sim`, `x86_64`), `-f,--features`, `-c,--config`, `--ci`.

## `tauri bundle`

Re-run only the bundling step from existing build output (skip cargo). Useful in CI matrices that build once then bundle separately.

Flags: `-b,--bundles`, `-c,--config`, `-t,--target`, `-d,--debug`, `--ci`.

## Environment Variables

- `TAURI_SIGNING_PRIVATE_KEY` / `..._PASSWORD` — updater signing
- `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` (app-specific), `APPLE_TEAM_ID`, `APPLE_API_KEY`, `APPLE_API_ISSUER` — macOS signing/notarization
- `WIX_PATH`, `NSIS_PATH` — override bundler tool locations
- `TAURI_BUNDLER_WIX_FIPS_COMPLIANT`
- `CI=true` — implies `--ci`

# `carbon` CLI Reference (v1 target)

The CLI is a single Rust binary built with `clap` (derive API) + `tokio`. Where it needs to evaluate `carbon.config.ts` or run Babel, it spawns a sidecar Node process and talks JSON over stdio.

```
carbon <command> [subcommand] [flags]
```

Global flags: `--config <path>` (default `./carbon.config.ts`), `--cwd <dir>`, `--verbose / -v`, `--quiet / -q`, `--json` (machine-readable output), `--no-color`.

---

## `carbon create <name>`

Scaffold a new app from a template.

```
carbon create my-app --template counter --runtime char
```

Flags:
- `--template <name>` — `counter` (default), `blank`, `tray-app`, `multi-window`.
- `--runtime <solid|char>` — picks Babel preset chain. Default `solid` until Char ships.
- `--package-manager <pnpm|npm|yarn|bun>` — default `pnpm`.
- `--git / --no-git` — initialise a git repo (default yes).
- `--skip-install` — don't run `pnpm install`.

Side effects: copies a template from `$CARBON_HOME/templates/<name>/` (templates fetched on first use from the registry under `templates/*`), runs install, prints next-steps.

Implementation: walks the template via `walkdir`, renders `{{handlebars}}` placeholders (`name`, `identifier`, `author`).

---

## `carbon dev`

Run the development loop with hot reload.

```
carbon dev --port 0 --open
```

Flags:
- `--port <n>` — HMR WebSocket port; `0` picks a free one. Default 0.
- `--host <addr>` — default `127.0.0.1`. `0.0.0.0` for LAN testing.
- `--open` — launch the app window once first build is ready.
- `--no-watch` — build once, run, exit on close.
- `--target <triple>` — cross-target dev (rare; usually engine-local).
- `--features <a,b>` — Cargo features forwarded to the runtime.
- `--debug-engine` — run the engine with `RUST_LOG=carbon=debug,wgpu=warn`.

Pipeline (concrete):
1. Sidecar Node loads `carbon.config.ts`, returns JSON.
2. Spawn the type-generator: walk `plugins/*/plugin.toml` → emit `.carbon/types/*.d.ts`.
3. Babel pass with `babel-preset-char` (or `babel-preset-solid-carbon`) + the Carbon DSL plugin → `.carbon/build/dev/*.js`.
4. esbuild with `--bundle --sourcemap=inline --format=esm` → `.carbon/build/dev/main.js`.
5. Launch the runtime with `--bundle .carbon/build/dev/main.js --hmr-port <n>`.
6. `notify-rs` watcher debounces to 50 ms; on change, re-runs steps 3–4 and pushes `{ type: "update", modules: [...] }` over the HMR WebSocket.
7. Plugin source change triggers `cargo build -p <plugin>`; engine receives `plugin-reloaded` IPC and reloads the dylib (see `roadmap/05-hot-reload-and-abi.md`).

Output artifacts: `.carbon/build/dev/`, `.carbon/cache/`, never the project root.

---

## `carbon build`

Produce a release bundle for the current platform (or a target triple).

```
carbon build --target x86_64-pc-windows-msvc --bundle msi,nsis
```

Flags:
- `--target <triple>` — Rust target triple. Defaults to host. Multiple via repeated flag.
- `--bundle <list>` — comma-separated bundle types: `msi`, `nsis`, `dmg`, `app`, `deb`, `rpm`, `appimage`, `updater`. Defaults per OS.
- `--release / --debug` — default `--release`.
- `--standalone` — embed engine in binary (Q1 in overview).
- `--out-dir <path>` — default `dist/<target>/`.
- `--features <a,b>`, `--no-default-features`.
- `--ci` — non-interactive, fail on prompt.

Steps: same 1–4 as `dev` but with production Babel/esbuild flags (`--minify`, drop sourcemaps unless `--sourcemap=external`), then:

5. Generate `carbon.permissions.lock` (union of `@needs` across the tree).
6. `cargo build --release --target <triple>` of the embedder crate, which `include_dir!`s `.carbon/build/release/`.
7. Hand off to `carbon-bundler` (in-tree crate). See `02-build-pipeline.md`.

Output: `dist/<target>/<bundle-type>/<app>-<version>.<ext>` plus `dist/<target>/updater/*.tar.gz` and `dist/<target>/updater/*.sig` if updater bundle requested.

---

## `carbon preview`

Run the production bundle without installing.

```
carbon preview --target x86_64-pc-windows-msvc
```

Convenience: locates the most recent `dist/<target>/<app>` binary and execs it. Useful for smoke-testing a release build.

---

## `carbon info`

```
carbon info
```

Print Carbon version, engine version, supported ABI versions, detected toolchains (`cargo`, `node`, `pnpm`, `zig`, `signtool`, `codesign`, `notarytool`, `wix`, `nsis`, `appimagetool`), OS/arch, and the resolved `carbon.config.ts`. `--json` for CI.

---

## `carbon doctor`

```
carbon doctor
```

Same detection as `info` but with diagnostic verdicts. Each check returns OK / WARN / FAIL with a remediation URL. Exits non-zero on any FAIL. CI uses this as a guard.

Checks:
- Toolchain versions within supported range
- `carbon.config.ts` schema valid
- Plugin manifests valid
- `@needs` decorators match `carbon.permissions.lock`
- Updater key present and matches public key in config (warn if missing)
- Code-signing certificates accessible (warn-only on dev machines)

---

## `carbon icon <input>`

```
carbon icon ./assets/logo.svg --out src-carbon/icons
```

Generate platform icon sets from a 1024×1024 source SVG/PNG. Produces `.ico` (multi-resolution), `.icns`, and `icon-*.png` at standard sizes. Wraps `image` crate + `ico` crate + `icns` crate, no external tool.

---

## `carbon signer <subcommand>`

ed25519 updater keys (minisign-compatible format).

- `carbon signer generate --out keys/ --password-env CARBON_KEY_PASSWORD`
- `carbon signer sign <file> --key keys/private.key --out <file>.sig`
- `carbon signer verify <file> --signature <file>.sig --public-key keys/public.key`

Implementation: `ed25519-dalek` for the crypto, `argon2` for password-based key encryption, file format compatible with `minisign` so existing tooling works.

---

## `carbon bundle`

Re-run only the bundler step on an already-built binary. Used in CI when sign step is split across machines.

```
carbon bundle --binary ./target/release/myapp --type msi
```

---

## `carbon plugin <subcommand>`

- `plugin create <name>` — `--lang <rust|zig>`, scaffolds from `SDK/template/<lang>`.
- `plugin add <name>[@<semver>]` — resolve from registry, write to `carbon-plugins.lock`, fetch source/binary, run `cargo build` if local-source plugin.
- `plugin remove <name>` — reverse.
- `plugin sync` — install everything in the lock; CI uses this.
- `plugin build` — build all local plugins (`plugins/*` dirs).
- `plugin publish` — see `04-plugin-distribution.md`.

---

## `carbon publish <subcommand>`

- `publish app --channel <stable|beta|nightly>` — upload `dist/**/<app>-<version>.*` and a freshly-generated `latest.json` to the configured backend (S3, R2, fs). See `03-publish-and-updater.md`.
- `publish plugin` — alias for `plugin publish`.

Common flags: `--dry-run`, `--backend <s3|r2|gcs|fs>`, `--bucket`, `--prefix`, `--key-env`, `--secret-env`.

---

## `carbon migrate`

Run on each Carbon major-version bump. Reads the project's `carbon.config.ts`, applies known transformations (config key renames, deprecated decorator rewrites, plugin manifest format upgrades). Each migration is a small Rust function registered in `migrations/v0_to_v1.rs` etc. Idempotent.

---

## `carbon completions <shell>`

Emits completion scripts for `bash`, `zsh`, `fish`, `pwsh`. Standard `clap_complete` output.

---

## Tool dependency matrix

| Command | External tools required |
|---|---|
| `dev`, `build` | `cargo`, `node` (sidecar for Babel) |
| `bundle msi` | WiX 4.x (`wix.exe` on PATH) |
| `bundle nsis` | NSIS 3.x (`makensis`) |
| `bundle dmg` | macOS host, `hdiutil`, `codesign` |
| `bundle app` | macOS host, `codesign` |
| `bundle deb` | `dpkg-deb` |
| `bundle rpm` | `rpmbuild` |
| `bundle appimage` | `appimagetool` |
| `signer` | none (in-process) |
| Authenticode signing | `signtool` (Windows SDK) or `osslsigncode` (cross-platform fallback) |
| Notarization | `notarytool` (Xcode CLT) |

`carbon doctor` checks each of these and surfaces install instructions for missing ones.

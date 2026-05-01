# Runtime v1 — Overview

> Output of research run; intended audience is the implementer. Read alongside `05-tauri-mapping.md` for gap context.

## What v1 means

A v1 release of the Carbon runtime is the first version that a third-party developer can pick up, scaffold an app with `carbon create`, run `carbon dev`, ship a signed installer to end users with `carbon build && carbon publish app`, and have those users receive an in-app update some weeks later. Everything that breaks that loop blocks v1; everything else is post-v1.

## Gap analysis vs Tauri 2.x

Carbon today is three READMEs and a counter-app. To match the floor Tauri 2.x sets, v1 needs:

| Area | Tauri has | Carbon has | Gap |
|---|---|---|---|
| Dev loop | `tauri dev` with HMR via Vite | nothing | full pipeline |
| Build | `tauri build` → cargo + bundler → installers | nothing | full pipeline |
| Bundling | msi/nsis/dmg/app/deb/rpm/AppImage | nothing | bundler |
| Code signing | signtool, codesign+notarytool | nothing | signing pipeline |
| Updater | ed25519-signed manifest, in-app plugin | nothing | manifest + client + key mgmt |
| Capabilities | v2 ACL + capability files | `@needs` decorator (DSL) | static collection works; runtime enforcement absent |
| Plugin distribution | npm + crates.io combo | template only | registry + lockfile |
| Plugin ABI | Rust + JS contract via `tauri-plugin` | Rust + Zig templates | ABI versioning policy unwritten |
| Type generation | hand-written | spec'd `plugin.toml → .d.ts` | implementation absent |
| IPC | invoke + channels + events | spec only | implementation absent |

Carbon also has things Tauri does not: the Babel DSL, Skia-direct rendering, Char framework, Zig plugin path. None of those reach users without the v1 plumbing above.

## Roadmap (5 phases)

Order matters. Each phase produces a working artifact; do not parallelise across phases without good reason.

**Phase 1 — Foundations (week 0–3).** `carbon` CLI binary in Rust (`clap` + `tokio`). `carbon create` template-copies the SDK example. `carbon info` and `carbon doctor` report toolchain (cargo, node, zig, signtool/codesign). No build yet — this phase only proves the CLI shape and the config schema (`carbon.config.ts` parsed via `swc` in a sidecar Node process; cached `.carbon/cache/config.json`).

**Phase 2 — Dev loop (week 3–8).** `carbon dev` runs Babel + esbuild + the Rust runtime in one process group. Watch via `notify-rs`. JS-side HMR via WebSocket on `127.0.0.1:0`. Plugin reload deferred. The `plugin.toml → .d.ts` generator runs as a pre-step. End of phase: `pnpm dev` in `counter-app` works.

**Phase 3 — Build & bundle (week 8–14).** `carbon build` → babel → esbuild → embed via `include_dir!` macro → `cargo build --release` → custom `carbon-bundler` crate that wraps WiX (msi), NSIS (nsis), `create-dmg` + `codesign` (dmg), `dpkg-deb` (deb), `rpmbuild` (rpm), `appimagetool` (AppImage). End: an unsigned installer per OS.

**Phase 4 — Sign & publish (week 14–18).** `carbon signer generate/sign/verify` for ed25519 updater keys (minisign-compatible). Authenticode/codesign integrations. `carbon publish app --channel {stable,beta,nightly}` uploads installer + `latest.json` manifest to a configured backend (S3-compatible by default). In-app updater: `@carbon/plugin-updater` Rust crate that polls the manifest, downloads diff, swaps binary on next launch.

**Phase 5 — Plugin distribution (week 18–22).** `carbon plugin {add,remove,sync}` against a registry (open-source HTTP API, see `04-plugin-distribution.md`). `carbon-plugins.lock` with sha256 + signature. ABI version refusal at load time.

Polish (telemetry, crash reports, error formatting, log rotation, perf baselines) interleaves with Phases 3–5. See `06-polish-checklist.md`.

## Open questions, resolved

**Q1: Does the engine ship inside each app's binary, or as a global runtime?**
Resolution: **Global runtime.** The counter-app README explicitly says "the engine is global (installed once on the host)". Apps embed only their JS bundle + assets + a thin shim that locates and invokes the engine. This makes installers tiny (~5–10 MB) and updates fast, at the cost of a one-time engine install during first run (handled by the installer post-install script). A `--standalone` flag on `carbon build` produces a fat binary for distribution scenarios where a runtime install is unacceptable (kiosks, sandboxed enterprise).

**Q2: What language is the CLI?**
Resolution: **Rust.** Same toolchain as the runtime, single distribution channel (`cargo install carbon-cli` plus prebuilt binaries via GitHub releases). Node sidecar only for things that genuinely need V8 (Babel transforms, evaluating `carbon.config.ts`).

**Q3: How do permissions get from `@needs` decorators in source to a lockfile?**
Resolution: **Babel collects, compiler unions, builder writes.** The Babel plugin emits a `.permissions.json` per module. The build step unions across all modules + plugins into `carbon.permissions.lock`. Runtime refuses to load if the live permission set diverges from the lockfile (CI gate). See `02-build-pipeline.md`.

**Q4: How does ABI versioning work between engine and plugins?**
Resolution: **Two numbers, one rule.** Each plugin declares `abi = "1.x"` in `plugin.toml`. Engine declares `abi_supported = ["1"]`. Mismatch → load refused with an actionable error. Patch versions never break ABI; minor versions are additive only; major versions are reserved for backwards-incompatible engine changes. Rust-side ABI is stabilised via `extern "C"` boundaries + a hand-rolled v-table; no `repr(Rust)` types cross the FFI line. Zig side mirrors the same C ABI surface.

## Success criteria for v1

- `carbon create` → `carbon dev` → `carbon build` → signed installer → end-user install → in-app update works for the counter-app on Windows, macOS, Linux.
- A third-party plugin published via `carbon plugin publish` and installed via `carbon plugin add` from a fresh project.
- Cold start <300 ms, first paint <500 ms, idle CPU <0.5 % on the counter-app.
- Crash on any thread produces a minidump that lands in the configured log directory; nothing leaks to stderr only.

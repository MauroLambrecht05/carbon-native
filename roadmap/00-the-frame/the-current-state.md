# The current state (honest snapshot)

This is where carbon-native actually is, today, in concrete numbers. The roadmap is meaningless if we don't know our starting point. Read this before any of the build initiatives so you can calibrate "how far is X from done" against the real baseline.

This snapshot reflects the state at the time the roadmap was written. It will go stale; refresh it every couple of months.

## What works today

The kernel binary `carbon-mini.exe` builds and runs. It opens a window via `tao`, reads input events, runs a JSX-driven UI written in Solid, paints into a tiny-skia pixmap, and presents through `softbuffer`. Bundle compilation produces `.qbc.zst` files (LZ4-compressed QuickJS bytecode); cold-load is in the few-millisecond range. HMR works via mtime polling — save a TSX file in `dev` mode and the UI reloads the bundle within ~200 ms (no state preservation; full reload).

Native plugins work. The plugin loader exists at `runtimes/mini/src/plugin_loader.rs`. Plugins are loaded via `libloading` from absolute paths. Four reference plugins ship: `carbon-clipboard` (221 KB DLL), `carbon-image` (image decoders), `carbon-audio` (cpal bindings), and `carbon-fast-math` (Rust-side Vector3/Matrix4 etc). Plugin commands are dispatched through the JS engine via per-cookie callbacks.

The capability system exists in skeletal form. Plugin manifests (`plugin.toml`) declare capability needs as strings; the app's `carbon.toml` grants them via `[plugins.<name>] capabilities = [...]`. Validation happens at plugin load. There is no granularity (you grant `clipboard`, not `clipboard.read: types=["text/plain"]`); there is no codegen yet; there is no lockfile. This is the layer where most of `04-security-and-capabilities/` happens.

The CLI exists as TypeScript-on-Bun (`cli/src/index.ts`) with a thin Rust shim (`cli/rust/src/main.rs`) for cache-hit fast-paths. Subcommands `run`, `build`, `dev`, `init`/`new`, `plugin` work. There is no `signer`, no `publish`, no `bundle`, no `doctor`, no `info`, no `icon`. The build pipeline is Bun.build + Babel + custom Vite-style plugins, producing the `.qbc.zst` bundle.

Demo apps exist: `kitchen` (the kitchen-sink playground), `counter-app`, `system-info-app`, `canvas-demo`, `audio-demo`, `image-viewer`, `3d-scene-explorer` (in progress). They build and run on Windows (most testing has happened there).

## What doesn't work today

**Binary size is 6.3 MB**, against a target of 1.5 MB. The 4× overage is because three things that should be plugins are statically linked into the kernel: `wgpu` (for the future `carbon-canvas` plugin), `cpal` and audio decoders (should be `carbon-audio`), and image decoders (should be `carbon-image`). Closing this gap is the whole of `02-binary-size-and-cold-start/`.

**There is no signing or notarization pipeline**. No code signing for the binary, no notarization on macOS, no signing for plugins. We can't ship to users right now. This is `09-distribution-and-updater/` and `04-security-and-capabilities/code-signing-strategy.md`.

**There is no updater**. We can't push a fix to users if we wanted to. The `latest.json` machinery doesn't exist.

**There is no installer**. No `.exe` installer (NSIS or MSI), no `.app/.dmg`, no `.deb`, no AppImage. Users would have to run the raw `carbon-mini.exe` from a folder.

**There is no docs site**. There are scattered markdown files in `docs/`, but no Astro/MDX site, no tutorial, no plugin author guide. A new developer cannot self-onboard.

**There are no production-grade error messages**. Errors are mostly raw Rust panics or untyped JS exceptions. There is no `Cnnnn` error code system, no remediation links, no `--json` output for tooling.

**HMR exists but doesn't preserve state**. Saving a file reloads the entire JS bundle, dropping all signals back to their initial values. The reactive-HMR work in `05-build-pipeline/reactive-hmr.md` is not started.

**Plugins don't hot-reload**. Plugin DLLs are loaded once at startup. `cargo build` in a plugin folder does nothing until you restart `carbon-mini.exe`. The hot-reload work in `03-plugin-system/hot-reload.md` is not started.

**There is no devtools inspector**. No scene-graph view, no reactivity graph, no IPC log, no frame timeline. The whole of `10-devtools-and-testing/` is greenfield.

**There is no accessibility tree integration**. AccessKit isn't wired in. Screen readers see nothing. This is `07-renderer/accesskit-strategy.md`.

**Text shaping is rudimentary**. We use `fontdue` for glyph rasterization, but real shaping (right-to-left, Indic scripts, CJK ligatures, mixed-direction lines) doesn't exist. Apps that need to render Korean, Arabic, or Hebrew text will look wrong. This is `07-renderer/text-shaping.md`, the largest single hidden engineering bill.

**There is no plugin marketplace, no `carbon plugin add` from a registry, no `plugin.toml` schema validation, no signed plugin distribution**. Plugins today exist as `path = "../../packages/carbon-clipboard"` Cargo deps in the carbon-native repo itself; there is no story for external authors.

**There is no `cargo --icf=safe`, no PGO, no BOLT, no Tracy zones**. The release profile uses `lto=fat, codegen-units=1, panic=abort, strip=symbols, opt-level=z`, which is sound but unmeasured. We have no startup profile, no per-frame profile, no idea where time is actually being spent.

**Cross-platform testing is informal**. Most development happens on Windows. Linux and macOS builds work but aren't continuously tested. The CI matrix is incomplete.

## What's half-finished

- The `cli/rust/src/main.rs` shim handles cache-hit cases but cache-miss falls back to spawning Bun. The split exists; the shim doesn't yet handle the production CLI surface (signer, publish, bundle, doctor).
- The `carbon-fast-math` plugin demonstrates the `rquickjs::Class` binding pattern. It works, but the pattern isn't yet documented as the recommended path for plugin authors to expose JS-callable Rust types.
- The plugin manifest schema exists but is incomplete. There's a `plugin.toml` parsing path but no schema validator, no `carbon plugin check`, no `requires_host_abi` field.
- The `@needs` decorator is conceptually defined in `carbon-ideas/DSL/docs/04-permissions.md` but the actual Babel collector hasn't been wired into the build pipeline. Today, capabilities in `carbon.toml` are hand-written, not derived.
- The `carbon-vite-plugin-three-bridge` (Babel JSX-subtree-lifting for r3f) works but is fragile around edge cases.

## What the binary actually contains

A breakdown of the 6.3 MB kernel binary, approximately:

- Around 2.5 MB: `wgpu` (with `dx12+wgsl` features). This is the largest single chunk and is the main target of `02-binary-size-and-cold-start/extract-wgpu.md`.
- Around 0.8 MB: `image` crate and its various format decoders. Should be the `carbon-image` plugin.
- Around 0.4 MB: `cpal` and audio bindings. Should be the `carbon-audio` plugin.
- Around 0.3 MB: `tokio` plus async machinery. Possibly entirely removable from the kernel — see `02-binary-size-and-cold-start/tokio-investigation.md`.
- Around 0.7 MB: tiny-skia.
- Around 0.7 MB: `rquickjs` + QuickJS itself.
- Around 0.4 MB: `tao` (windowing).
- Around 0.3 MB: `taffy` (layout).
- Around 0.2 MB: `fontdue` and font data.
- Around 0.4 MB: everything else (serde, toml, lz4_flex, libloading, anyhow, etc.).

If we extract wgpu + image + audio + tokio, the kernel would be approximately 2.0 MB. With `--icf=safe`, additional 50–500 KB savings. With LTO at `lto=fat` (already enabled) plus `opt-level=z` (already enabled), we're already in the diminishing-returns zone. **The rough math: post-extraction kernel is around 1.6 MB, which is the realistic v1 number.** Hitting 1.5 MB exactly is a stretch goal.

## What we do not yet measure

We have no production-quality metrics for any of these:
- Cold-start time to first frame.
- First-paint time.
- Idle CPU usage.
- Idle memory usage.
- Frame budget breakdown.
- FFI call latency p99.
- Reactive update latency p99.
- Bundle compilation time (cold and warm).
- HMR end-to-end latency.

This is what `16-performance-baselines/` is about. **Every "perf is fine" or "perf is bad" statement made in this roadmap is a guess until the Tracy zones in `02-binary-size-and-cold-start/tracy-instrumentation.md` exist.** That work is one of the highest-leverage things we can do, because it lets us prioritize the rest.

## What testing exists

- Per-crate Rust unit tests (`cargo test`).
- A few integration tests that exercise the plugin loader.
- No end-to-end tests of any app.
- No snapshot/golden-image tests.
- No accessibility tests.
- No fuzz tests.
- No CI matrix that runs the demo apps.

This is `10-devtools-and-testing/` and `16-performance-baselines/`.

## How to read this against the rest of the roadmap

When a build initiative says "ship X by v1.0," cross-check against this file:

- If X is "already done," the work is to harden, document, and not regress.
- If X is "half-finished," there's a known starting point and a known endpoint; the effort estimate should reflect both.
- If X is "doesn't work today," the effort estimate should reflect greenfield work.
- If X is "we don't measure," step zero of any work on it is to add measurement.

The biggest single risk in this roadmap is overestimating where carbon-native is. v1.0 is a lot of work from where we actually are. The good news is the architectural decisions are mostly right; the bad news is most of the production polish (signing, updater, installers, docs, devtools, testing) is not started, and that's the work that turns a working prototype into a shippable framework.

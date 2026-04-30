# The dev loop (`carbon dev`)

`carbon dev` is the command the developer runs once when they sit down to work, then leaves running for hours. Everything else they do — saving files in the editor, switching between windows, reading errors, seeing changes — is mediated by what `carbon dev` does in the background. The quality of `carbon dev` is the most visible quality signal of the framework. If it feels slow, jittery, or unreliable, the developer thinks the whole framework is slow, jittery, and unreliable, even if the runtime itself is excellent.

This file describes what `carbon dev` does, what the latency targets are, and what the harder decisions inside it are.

## The end-to-end shape

What happens, in order, from `carbon dev` invocation to first paint:

1. The CLI parses arguments and config. It reads `carbon.toml`, validates it against the schema, resolves plugin paths, checks ABI versions. Time budget: under 50 ms.
2. The CLI starts the build pipeline (`05-build-pipeline/`). Babel + Bun.build + the bytecode compiler + LZ4 produce the initial `.qbc.zst` bundle. Time budget cold: under 5 seconds for a 200-file project. Time budget warm (cache hit on every file): under 100 ms.
3. The CLI launches `carbon-mini.exe` as a child process, passing the bundle path and the dev-mode flag. The kernel starts up, opens a window, loads the bundle, and paints. Kernel cold-start: under 100 ms (target; not yet measured — see `02-binary-size-and-cold-start/tracy-instrumentation.md`).
4. The CLI starts a file watcher on the project tree. It also starts the inspector wire server (`10-devtools-and-testing/`) on a localhost port if `--inspect` was passed.
5. The CLI prints the dev-mode banner: project name, kernel version, plugins loaded, dev URL, inspector URL.
6. The user starts editing.

Subsequent loop, on each save:

1. File watcher debounces 50–100 ms (avoid rebuilding on the editor's atomic-save sequence).
2. Build pipeline runs incrementally. Cache lookup hits for all files except the changed one. Single-file rebuild: under 100 ms (target).
3. Sourcemap is composed. Bytecode is regenerated. New `.qbc.zst` is produced.
4. The CLI sends a "reload" signal to the running kernel (today this is via mtime polling on the bundle file; tomorrow via the inspector socket).
5. The kernel either does a full bundle reload (current behaviour, ~200 ms, all signals reset) or a state-preserving HMR (target behaviour, see `05-build-pipeline/reactive-hmr.md`, around 50–80 ms with state preservation).
6. The user sees the change.

End-to-end target: **under 250 ms from save to visible change, with state preservation, on a typical project.** That's a Flutter-class hot-reload experience, which is the bar.

## Latency breakdown and targets

These are the v1.0 latency targets, broken down by phase:

| Phase | Cold (first run) | Warm (typical save) |
|---|---|---|
| File-watch debounce | n/a | 50 ms |
| Build pipeline | <5 s | <100 ms |
| Bytecode + LZ4 | included above | included above |
| Reload signal | n/a | <5 ms |
| Bundle re-eval (no HMR) | included in cold-start | ~200 ms |
| Reactive HMR (state-preserving) | n/a | <80 ms |
| Visible repaint | <100 ms | <16 ms (one frame) |
| **End-to-end save→pixel** | **n/a** | **<250 ms** |

These targets are not "where we are." They are "where v1.0 has to be." Today the warm save→pixel path is more like 1–3 seconds because there's no build cache (`05-build-pipeline/build-cache.md`) and HMR is full-bundle (`05-build-pipeline/reactive-hmr.md`).

## The file-watching layer

Cross-platform file watching is a famously hard problem. Linux's inotify, macOS's FSEvents, and Windows's ReadDirectoryChangesW all behave differently on edge cases (atomic-save patterns, symlinks, network filesystems, filesystem-cache invalidation). The Rust ecosystem has converged on `notify-rs` as the common abstraction; the JS ecosystem uses `chokidar`.

Today the CLI uses `chokidar` (because the CLI is TS). If the language choice in `language-choice.md` lands on Rust or hybrid, the watcher migrates to `notify-rs`, which is meaningfully more reliable on edge cases (chokidar has a known issue with certain editor save patterns producing duplicate events).

Either way, the watcher debounces (collects events for 50–100 ms before triggering a rebuild) to avoid rebuilding on the editor's atomic-save dance. JetBrains IDEs and VS Code both write `file.tmp` then rename to `file`, which produces 2–4 events per save without debouncing.

## What gets watched

Source files (`*.tsx`, `*.ts`, `*.css`, `*.svg`, etc.), `carbon.toml`, the plugin lockfile, plugin source if `cargo build --watch` is enabled in the plugin folder, and selected dotfiles (`.env*`, `prettier.config.*`).

What does NOT get watched: `node_modules` (huge cost, no value), `.git`, `target/` (Rust build artifacts), the build-output directory (`dist/`).

Watcher restart logic: if `carbon.toml` changes, the entire dev session restarts (config changes can affect every other thing). If a plugin lockfile changes, the running plugins are unloaded and reloaded (depends on `03-plugin-system/hot-reload.md` shipping).

## Inspector integration

`carbon dev --inspect` starts a websocket server on localhost (default port 9229, the Node.js convention). The inspector is the carbon-native devtools — scene-graph viewer, reactivity graph, IPC log, frame timeline. The protocol is CDP-shaped (`10-devtools-and-testing/cdp-shape-question.md`), which means in v2 you can attach Chrome DevTools to a running carbon-native dev process for free.

The inspector server is opt-in (`--inspect` flag) for v1.0 and on-by-default for v1.1+. The reason it's opt-in initially: until the inspector front-end is polished, the connection-refused-by-no-client log noise is annoying.

## Error display in `dev` mode

When the build pipeline errors, the dev loop is the place the error first surfaces. Three categories:

1. **Build-time errors** (Babel/Bun.build/bytecode compiler). Display in the terminal where `carbon dev` runs. Use the structured-error system from `error-ux.md`. Print the source location, a line of context, the underlying error message, and a remediation link if known.
2. **Runtime errors** (the JS app threw, or a plugin panicked). Print to the terminal AND, in v1.1, push to the inspector AND, in v1.2, overlay in the running window with a developer-mode error overlay. The overlay is a JSX component shipped in dev builds only; release builds strip it.
3. **Plugin-load errors** (signature failed, ABI mismatch, missing capability grant). Print to terminal, show the affected plugin name + reason + remediation ("Add `[plugins.foo] capabilities = [\"...\"]` to carbon.toml").

The first version of `carbon dev` ships with all three going to the terminal only, in `miette`-styled blocks. Inspector and overlay come in v1.1.

## What `--port`, `--host`, etc. mean

`carbon dev --port 3000` doesn't do what it does in Vite. Vite's `--port` is the dev server port (the HTTP port that serves your app to the browser). carbon-native has no dev server in that sense — the app runs in the kernel, not in a browser tab. So `--port` only applies to the inspector socket. To avoid confusion, we should call it `--inspect-port`, with `--port` reserved for any future dev-server mode (which probably won't happen).

`--host` is also irrelevant — the inspector socket is localhost-only, never bound to 0.0.0.0. Coffee-shop-wifi attack class is closed by default. Per the security guardrails, no exception.

## What `carbon dev` does NOT do

- **Does not open a web browser to a localhost URL.** The app is the window. There's no separate browser to open.
- **Does not start a separate "API server."** Plugins handle that. If you have an HTTP-server plugin, it's a plugin command; the dev loop just keeps the plugin loaded.
- **Does not auto-update itself, the kernel, or plugins.** Auto-updates happen via `09-distribution-and-updater/`, never silently.
- **Does not phone home.** No telemetry. No analytics. No "anonymous usage statistics." Per the security guardrails, never.

## Failure modes and recovery

The dev loop is long-running. It needs to handle:

- **Plugin crash**: detected, plugin marked as quarantined, error printed, dev loop continues. Kernel doesn't die.
- **Kernel crash**: detected (child process exited unexpectedly), error printed, kernel re-launched after a 1-second backoff. Build pipeline state preserved.
- **Build pipeline hang**: 30-second timeout per build, then killed and re-attempted. If the user has fed something pathological (a 100 MB JSON import), the timeout catches it.
- **Watcher crash**: detected, watcher re-initialised. The user might miss one save's worth of changes; banner prints "watcher restarted, save again."
- **Bundle file corruption**: detected at kernel-load time (LZ4 decompress fails or bytecode header is wrong), full rebuild forced.
- **`carbon.toml` becoming invalid**: dev session pauses, error printed, watcher waits for `carbon.toml` to become valid again before resuming. Don't restart the kernel until it does.

The principle: **`carbon dev` should never silently crash.** If something's wrong, the developer sees it in the terminal with enough context to understand what happened. A dev loop that quits without explanation is the worst possible UX.

## Open sub-questions inside the dev loop

These can be decided once the language choice in `language-choice.md` is settled, but you should know they're open:

1. **Stop-and-restart vs in-place reload semantics for `carbon.toml` changes.** Today `carbon.toml` changes restart the kernel. This is safe but jarring. Could we detect *which* fields changed and only restart for breaking changes? Probably yes; not v1.0 priority.
2. **Build cache shared between `dev` and `build`.** They use the same Babel + Bun.build + bytecode pipeline. The cache from one should warm the other. Implementation detail, but easy to get wrong.
3. **`--inspect` open-by-default in dev?** Probably yes for v1.1, definitely yes for v2. v1.0 conservative (opt-in).
4. **Which port for `--inspect-port`?** Default 9229 (Node convention) is fine. Could also pick a fresh number to avoid Node-tooling collision.
5. **Does `carbon dev` watch plugin source?** If a plugin lives in `./plugins/foo/`, should saving `./plugins/foo/src/lib.rs` trigger a plugin rebuild + reload? Probably yes, gated by the plugin-hot-reload work in `03-plugin-system/hot-reload.md`.

These can wait. The dev-loop shape above is the v1.0 commitment.

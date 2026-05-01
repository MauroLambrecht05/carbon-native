# Build pipeline integration

This file describes how the CLI talks to the build pipeline. The pipeline itself — what Babel does, what Bun.build does, how the bytecode compiler works, how the cache is keyed — is in `05-build-pipeline/`. This file is connective tissue: the CLI's responsibility for invoking the pipeline, the boundary between the CLI process and the pipeline process, and how errors and progress cross that boundary.

## The boundary

There is one obvious question to settle: **where does the CLI end and the build pipeline begin?**

In the current architecture, the boundary is fuzzy. `cli/src/index.ts` is itself a Bun process. It directly invokes Bun.build's API. Babel runs as a JS module inside the same process. There is no IPC, no serialization, no process boundary. CLI and pipeline are the same thing.

This is fine when the CLI is also TS-on-Bun. It becomes a real question once the CLI is anything else (Rust, Zig). The choice in `language-choice.md` determines which of the two patterns below applies.

### Pattern A: CLI is the pipeline (TS-on-Bun option)

The CLI is itself the Bun process that runs the build. There is no separate pipeline process. The CLI imports `@carbon/build`, calls `build()`, and writes the result. Errors propagate as JS throws.

Pros: zero IPC overhead, errors are naturally typed, debugging is single-process.

Cons: the CLI is bound to Bun. Operations verbs that don't need the pipeline (signer, doctor, info) still pay the Bun startup cost.

### Pattern B: CLI dispatches to a separate pipeline process (Rust/Zig CLI options)

The CLI is a Rust (or Zig) binary. When a verb needs the pipeline (`build`, `dev`, `bundle`), the CLI spawns Bun on a build-pipeline entrypoint, communicates over JSON-on-stdio, and reads results back.

Pros: CLI is a single binary; operations verbs are fast; pipeline can be replaced with a different runtime later without touching the CLI.

Cons: IPC overhead per build (~50 ms on Windows, ~20 ms on Linux/macOS for spawning Bun and exchanging the initial handshake). Errors cross a serialization boundary.

For long-running `carbon dev`, the cost is paid once at startup and amortised over the dev session — irrelevant. For `carbon build` (one-shot), the IPC overhead is a small fraction of the build itself. For warm rebuilds (cache hit), the overhead is comparable to the rebuild work itself, which is meaningful.

## What the build pipeline gets called with

Whichever pattern, the pipeline takes inputs from the CLI:

- **The project root path.**
- **The current `carbon.toml` parsed into a struct.**
- **The lockfile parsed into a struct.**
- **The list of source files to build (or "all" for cold build).**
- **Build mode: `dev`, `build`, `bundle`-prep.**
- **Cache directory path.**
- **Output directory path.**
- **Optional: a watch-mode handle for incremental rebuilds.**

The pipeline produces outputs:

- **The compiled bundle path (`.qbc.zst`).**
- **Source maps.**
- **The asset manifest (paths + content hashes).**
- **The capability lockfile derived from `@needs` annotations.**
- **The plugin-types `.d.ts` files.**
- **Any warnings or errors, with file/line locations.**

In Pattern A, this is a function call. In Pattern B, this is JSON over stdio.

## Progress reporting and live output

`carbon dev` users want to see progress. Spinners, "compiling foo.tsx (12/200)", error overlays. The CLI is responsible for displaying this; the pipeline is responsible for emitting it.

The protocol is event-based. The pipeline emits events; the CLI renders them.

Events the pipeline emits:

- `phase_start { phase: "babel" | "bundle" | "bytecode" | "asset" }`
- `phase_progress { phase, files_done, files_total }`
- `phase_end { phase, duration_ms }`
- `file_built { path, duration_ms, cache_hit: bool }`
- `warning { code, message, location }`
- `error { code, message, location, remediation_url }`
- `bundle_ready { bundle_path, asset_manifest_path, capabilities_lock_path }`

In Pattern A, these are direct callback invocations. In Pattern B, they're JSON lines on stdout (one event per line, deterministic schema).

The CLI consumes the event stream and renders. Renderers vary by output mode:

- **Default (interactive TTY)**: spinners, progress bars, colour, error overlays.
- **`--json`**: events forwarded directly to stdout as JSON lines (tooling consumes them).
- **`--quiet`**: only `warning`, `error`, and `bundle_ready` events printed.
- **`--verbose`**: every event printed in detail.

This pattern matches how `cargo --message-format=json` works. We pick the same shape so existing tooling can interop.

## Error propagation

When the pipeline errors, the error needs to reach the developer with full fidelity. The flow:

1. Pipeline catches the error.
2. Pipeline maps it to a `Cnnnn` code (per `error-ux.md`).
3. Pipeline emits an `error` event with code, message, file:line:column location, and a remediation URL.
4. CLI receives the event and renders. In TTY mode this means highlighted source context (a few lines around the error), the error text, the code, and a "for more help: <URL>" line. In `--json` mode, it's the JSON payload.

The pipeline does NOT throw with an opaque stack trace. Every error is structured. This is the pattern miette enforces in Rust; we extend it across the JS pipeline too.

A pipeline error doesn't necessarily mean exit. In `dev` mode, the dev loop catches the error, prints it, and waits for the next file change to retry. In `build` mode, errors are fatal and `build` exits non-zero.

## Cache directory layout

The build cache lives at `./.carbon/cache/` (per-project, gitignored by default in scaffolds). Layout:

```
.carbon/cache/
├── dsl/                    # Per-file DSL-pass output, keyed by content+config hash
│   ├── 7a/
│   │   ├── 7a3f9c1b...bin  # bincode/MessagePack encoded {code, map, metadata}
│   │   └── 7a4e2a9d...bin
│   └── ...
├── bundle/                 # Composed bundles
│   ├── dev.qbc.zst
│   └── prod.qbc.zst
├── assets/                 # Content-addressed asset cache
│   └── b1/
│       └── b1234567...png
└── plugin-types/           # Generated .d.ts files
    └── carbon-clipboard.d.ts
```

The CLI is responsible for ensuring this directory exists before invoking the pipeline. The pipeline reads and writes within it.

`carbon clean` (covered in `command-surface.md`) blows away `.carbon/cache/`.

## What the CLI does to the bundle after the pipeline produces it

For `carbon build`:

1. Pipeline produces the bundle.
2. CLI copies it to `dist/bundle.qbc.zst`.
3. CLI copies the kernel binary (the embedded `carbon-mini.exe`-equivalent for the target OS) to `dist/`.
4. CLI writes the platform-specific entrypoint (rename, chmod, etc.).
5. CLI writes the Info.plist (macOS) or executable resources (Windows) or .desktop file (Linux).

This is the unsigned-and-unbundled build. `carbon bundle` (next file: `signer-and-publish.md` covers it) takes this and produces installer formats.

For `carbon dev`:

1. Pipeline produces the bundle to a temp file.
2. CLI atomically replaces `dist/dev.qbc.zst` with the temp file.
3. CLI signals the running kernel via the inspector socket (or, today, mtime polling) to reload.
4. Kernel reloads, repaints, the dev session continues.

## How the kernel is shipped with the CLI

The CLI ships with one or more kernel binaries embedded as resources or fetched from the carbon-native artifact server during install. The kernel is OS+arch-specific, and we ship matching ones for x86_64-windows, aarch64-macos, x86_64-macos, x86_64-linux, aarch64-linux. (Other targets per demand.)

When `carbon build` runs, the CLI picks the right kernel for the build target (host OS by default; `--target <triple>` overrides for cross-compilation, which depends on `09-distribution-and-updater/cross-compilation.md`).

The kernel and CLI versions must match. A `carbon build` with a CLI on 0.5.0 and a stale kernel from 0.4.0 isn't a valid combination. The CLI checks at build time and refuses if mismatched, pointing at "carbon self-update" or the package manager.

## What `carbon dev` keeps in memory

For a long-running `dev` session, the CLI keeps:

- The watcher (`notify-rs` or `chokidar` handle).
- The pipeline process (in Pattern B) or the pipeline state (in Pattern A).
- The kernel child process (and its stdout/stderr pipes).
- The inspector socket server.
- The build cache state (in-memory hot cache layer; on-disk cache is the cold layer).

Memory budget for the CLI process during `dev`: under 200 MB on a 200-file project. Most of this is the in-memory cache. Should not grow unbounded — cache is bounded by either count or size, with LRU eviction.

## What "incremental" means in `dev` mode

When a file changes, only that file's pipeline output is recomputed. Files that depend on it are NOT recomputed unless the changed file's *exports signature* changed (the set of symbols it exports plus their type shapes). Editing the body of a function doesn't ripple. Adding/removing/renaming an export does.

This is the cheap subset of incremental compilation. Doing the full thing (every transitive type-check is incrementally cached) is `05-build-pipeline/incremental-graph.md`'s problem.

The CLI's role is to invoke the pipeline with the change-set and trust the pipeline to handle the incrementality correctly. The CLI does not maintain its own dependency graph.

## Watch-mode lifecycle

`carbon dev` keeps the pipeline state alive between rebuilds. In Pattern A, this is just keeping objects in memory. In Pattern B, the spawned Bun process lives for the whole session — it doesn't exit between rebuilds. Each rebuild is a JSON message on stdin saying "files X, Y, Z changed, rebuild."

This avoids the per-rebuild process spawn cost. It also means the pipeline keeps a warm Babel + Bun.build state between rebuilds, which is the difference between "warm rebuild is 100 ms" and "warm rebuild is 1 second."

If the pipeline process dies (panic, OOM, etc.), the CLI detects, restarts it, and recomputes a cold pipeline state. The user sees a "pipeline restarted" message.

## The cold build optimization

When the user runs `carbon build` cold (no cache), the pipeline has to do real work. Targets:

- 200-file TSX project: under 5 seconds.
- 500-file TSX project: under 15 seconds.
- 1000-file TSX project: under 30 seconds.

These are achievable with the work in `05-build-pipeline/`. They're not achievable today without the cache (today: 8–16 seconds for 200 files cold, and warm is the same as cold because there's no cache).

The CLI's contribution to the cold-build budget is small (under 100 ms of orchestration overhead). Almost all the time is in the pipeline.

## What the CLI does that the pipeline does NOT do

- File watching.
- Process lifecycle management of the kernel and the pipeline itself.
- Inspector socket setup.
- Signal handling (Ctrl-C, SIGTERM, etc. — graceful shutdown of pipeline + kernel + watcher).
- Reading and parsing `carbon.toml` (the pipeline gets a parsed struct).
- Resolving plugin paths.
- Updating the lockfile after `carbon plugin add` or `carbon plugin sync`.
- Anything to do with signing or publishing.

These are CLI concerns, not pipeline concerns. The pipeline is purely "given inputs, produce outputs."

## Open sub-questions

1. **Pattern A or Pattern B?** Falls out of `language-choice.md`. If the CLI is TS-on-Bun (status quo), Pattern A. If anything else, Pattern B.
2. **In Pattern B, is the pipeline a single long-lived process or one-per-build?** Long-lived for `dev`, fresh for `build` and `bundle`. The fresh process amortises over the build's wall-time anyway.
3. **What happens when `carbon.toml` changes mid-`dev`?** Pattern A: re-run config parsing in-process, restart the pipeline state. Pattern B: kill and restart the pipeline process. Either way, the user experiences a "config changed, restarting" pause.
4. **Plugin builds: in-process or out-of-process?** Plugin builds are `cargo build` or `zig build` invocations. Always out-of-process (we don't link cargo into the CLI). The output is a `.dll/.so/.dylib` that gets copied into `.carbon/plugins/`. This is more naturally the CLI's job than the pipeline's.

These don't need answers until the language choice settles.

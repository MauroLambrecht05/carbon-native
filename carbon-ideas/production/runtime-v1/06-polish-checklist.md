# v1 Polish Checklist (non-CLI)

The CLI work in `01-cli-commands.md` is the visible 80%. The invisible 20% is what makes Carbon feel solid in production. Each item below is a v1 blocker unless flagged otherwise.

## Crash handling

**Goal:** any panic, segfault, or assertion failure on any thread (UI, render, plugin, worker) produces a minidump in a known location, with a sanitised stack trace, optionally uploaded to a configurable endpoint.

- Integrate `minidump-writer` (Mozilla's port of breakpad's writer) for the engine process.
- For Rust panics: install a panic hook that writes a `.dmp` plus a `.json` sidecar with thread, message, and a sanitised module list.
- For C++/Skia crashes: register the OS crash handler (`SetUnhandledExceptionFilter` on Windows, `signal`/`sigaction` on Unix) before any other code runs.
- Plugins running in-process inherit the same handler; plugins running in subprocess have their own writer + parent collects on `SIGCHLD`.
- Optional: `sentry-rust` integration behind `--feature sentry`. Default off; opt-in via `carbon.config.ts → telemetry.crashes.endpoint`.
- `carbon doctor` reports whether crashes from the last 30 days exist locally.

## Log file locations & rotation

**Per-OS conventions, not project-relative paths:**

- Windows: `%LOCALAPPDATA%\<bundle.identifier>\logs\`
- macOS: `~/Library/Logs/<bundle.identifier>/`
- Linux: `${XDG_STATE_HOME:-$HOME/.local/state}/<bundle.identifier>/logs/`

Rotation: `tracing-appender::rolling::daily` with 14-file retention by default; configurable. File names `engine-YYYYMMDD.log`. Plugin logs are isolated: `plugins/<name>-YYYYMMDD.log`.

`carbon dev` mirrors logs to stderr in addition to file. `carbon build` apps default to file-only; a `--verbose` flag at app launch promotes them to stderr too.

## Error formatting

Every error surfaced to the user must answer three questions: *what happened*, *why it matters*, *what to do*. Implementation:

```rust
#[derive(thiserror::Error, Debug)]
pub enum BuildError {
    #[error("Failed to load carbon.config.ts at {path}")]
    ConfigParse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
        #[help("Run `carbon doctor` to validate the config schema.")]
        help: (),
    },
    // ...
}
```

Use `miette` for diagnostic rendering (source spans, colour, `--no-color` honoured). Critical errors print the same JSON to stderr if `--json` is set, so CI can parse them.

## Config schema validation

`carbon.config.ts` is evaluated in a Node sidecar; the resulting JSON is validated against a Zod schema embedded in the Carbon CLI. Validation errors point at exact paths:

```
ERROR  carbon.config.ts → bundle.windows.wixTemplate
       Expected string, got: number (42)
       at carbon.config.ts:14:23
```

Schema versioning: `version: 1` field at the top of the config; `carbon migrate` upgrades.

## IPC schema versioning

The wire format between engine and plugin (and between engine and JS) is schema-versioned. Each message header carries `(major, minor)`:

- Major mismatch → load fails, friendly error.
- Minor mismatch → engine and plugin negotiate down to the lower minor. New fields must be optional.

Schemas live in a `carbon-ipc-schema` crate; both sides depend on it. CI gate: schema-breaking changes require a major bump of the runtime ABI version.

## Plugin sandboxing (v1 floor)

v1 ships with **process-isolated plugins by default**. The engine spawns each plugin as a child process; communication via `tokio::net::UnixStream` (Unix) or named pipe (Windows). Cost: ~50–200µs per call; mitigated by the DSL's compile-time call batching.

Out of v1 (defer to post-v1):
- macOS sandbox-exec / Windows AppContainer / Linux seccomp+landlock profiles.
- WASM plugin tier.

In v1: documentation that explicitly says "Carbon plugins are *contained* (process-isolated, crash-isolated) but not *untrusted* — install only plugins you trust." Don't oversell the sandbox.

## Performance baselines

Carbon publishes target numbers and CI guards them:

- **Cold start to first window visible:** <300 ms (counter-app, M1 / Ryzen 5800X / mid-tier hardware).
- **First paint after window visible:** <500 ms.
- **Idle CPU at the desktop (no animation, focused):** <0.5 % on a 4-core machine.
- **Idle memory after first paint (counter-app):** <80 MB RSS.
- **Per-call FFI latency (process-isolated plugin):** <500µs p99.
- **Reactive update → first frame:** <16 ms p99 on a 60 Hz display.

CI runs benchmarks (`carbon bench`) on a fixed runner per release; regressions >10 % fail the PR.

## Telemetry opt-in

Carbon collects nothing by default. Apps opt their *users* in with explicit consent:

```ts
import { telemetry } from "carbon:telemetry";
await telemetry.consent({
  prompt: "Help improve Carbon by sending anonymous usage stats?",
  link: "https://example.com/privacy",
});
telemetry.event("counter_incremented");
```

Carbon ships with an OpenTelemetry exporter (`@carbon/otel`) but no built-in collector. The `@needs("telemetry:emit")` capability gates emission so the user's permission lock catches accidental telemetry.

Crashes are similar: opt-in via `carbon.config.ts → telemetry.crashes.endpoint`. Even when on, PII filtering is automatic (paths under `~`, env vars, command-line args redacted before upload).

## Observability surface

Three streams:
1. **Logs** — `tracing` macros (`info!`, `error!`); structured fields; `RUST_LOG` honoured; JSON output via `--log-format json`.
2. **Metrics** — counters, gauges, histograms via `metrics` crate. Exposed on `localhost:9090` in dev (Prometheus format) when `--metrics` is set. No exposure by default.
3. **Traces** — spans across the per-frame scheduler, FFI calls, plugin callbacks. OTLP export when configured. Devtools (`--inspect`) shows the same traces inline.

## Versioning policy

- **Engine version:** semver. Breaking changes only on major.
- **Engine ABI version:** integer, increments on any breaking ABI change. Multiple engine majors can support the same ABI.
- **DSL version:** semver, decoupled from engine; `carbon migrate` upgrades source.
- **Plugin SDK version:** semver, decoupled from engine; matched against ABI compatibility table at build.
- **`carbon-plugins.lock` schema:** integer `version` field; CLI refuses unknown versions.

Document this matrix prominently in the v1 release notes; it is the single document third-party plugin authors must read.

## Doctor checks (`carbon doctor`)

A passing `doctor` is the prerequisite for "Carbon works on this machine". It must check:

- Cargo, rustup, node, pnpm versions in supported range.
- Zig if any local plugin uses the Zig template.
- Platform bundler tools (WiX/NSIS on Windows, Xcode CLT + notarytool on macOS, dpkg/rpm/appimagetool on Linux as applicable).
- Code signing certs accessible (warn-only).
- Updater key + public key present and matching (warn-only).
- `carbon.config.ts` schema valid.
- Plugin lockfile + manifest consistency.
- `@needs` decorators ⊆ `carbon.permissions.lock`.

Each check links to a remediation page. Exits non-zero on any FAIL.

## Documentation deliverables for v1

(Not strictly polish, but blocks "v1" in any meaningful sense.)

- A 10-page tutorial that gets a third-party from zero to a signed installer.
- Reference for every CLI command (auto-generated from `clap` + hand-edited prose).
- Plugin author guide with the ABI version table.
- "Compared to Tauri" page (see `05-tauri-mapping.md`).
- Threat model document linked from the security section.

## Out of v1, must be on the roadmap

These should be explicit "not in v1" decisions, not silent omissions:

- WASM plugin tier.
- Mobile (Android, iOS).
- macOS sandbox-exec / Windows AppContainer profiles.
- Multi-version engine coexistence (currently: one engine per host).
- Ahead-of-time compiled JS (we ship esbuild output; AOT comes later).
- Hot reload of plugins (engine restart is acceptable for v1).

Documenting these as deferred is itself a polish item — users need to know what to expect.

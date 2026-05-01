# Choice: what language is the CLI written in?

This is the load-bearing decision in the CLI epic. Every other CLI question depends on it. It also has emotional weight beyond its technical weight, because "we're rewriting the CLI in Zig" is a much more discussable announcement than "we're switching the build cache key from BLAKE3 to xxHash."

This document lays out the four real options, what each one buys, what each one costs, what comparable projects have done, and the question for you to decide. **It does not pre-decide.** When you've chosen, tell me which option, and I'll write the consequences into the affected files in this epic and the epics it touches.

## What the CLI actually has to do

Before evaluating languages, get clear on the workload. The CLI does five categories of work:

1. **Argument parsing and dispatch.** Read `process.argv`, decide which subcommand to run. Cheap. Every language is fine at this.
2. **Driving the build pipeline.** Invoke Bun.build, run Babel transforms, run the bytecode compiler, LZ4-compress the output. The hot loop. Most of the wall-clock time when the user runs `carbon dev` or `carbon build`.
3. **File-system operations.** Watching files for `dev` mode, reading `carbon.toml`, walking the project tree, writing build artifacts.
4. **Crypto and signing operations.** ed25519 keypair generation, signing manifests, verifying signatures, talking to cloud HSMs (Azure Key Vault, DigiCert KeyLocker, SignPath).
5. **Networking.** `carbon publish` uploads to S3/R2/GCS. `carbon plugin add` fetches from URLs and verifies hashes. `carbon doctor` may ping a "does my Apple Developer ID work" endpoint.

The first category is trivial. The other four have real language-choice consequences.

## What carbon-native has today

A hybrid. The user runs `carbon`, which executes a small Rust binary at `cli/rust/src/main.rs`. That binary handles cache-hit fast-paths (commands like `--version`, `--help`, and re-runs of `dev` where everything's already built — the kind of thing where startup time dominates wall-clock time). For everything else, the Rust binary spawns Bun on `cli/src/index.ts`, which is a TypeScript program that drives the build pipeline.

This split exists because the build pipeline is fundamentally a TypeScript thing — Babel is JavaScript, Bun.build is JavaScript, the custom Vite-style transforms are JavaScript. Re-implementing all of that in Rust would be a multi-month project for no measurable user-facing speedup, since the JS pipeline is what consumes most of the time anyway. So the Rust shim is just the entry point and fast-path; the TS layer does the work.

The shim is around 3 MB compiled. The TS layer requires Bun to be installed (about 50 MB system dependency on the developer's machine, but Bun is also useful for app authors so it's not pure overhead).

## Option A: stay TS-on-Bun + Rust shim (status quo)

The current arrangement. No migration cost. Familiar to anyone who's worked on the project. Builds run native Bun without IPC overhead. The Rust shim handles the latency-sensitive paths.

**What it buys:**
- Zero migration cost. Already works.
- Build pipeline integration is direct — the CLI *is* the Bun process that runs Babel and Bun.build, no IPC envelope per build.
- TypeScript developers can contribute to the CLI without learning Rust. Large contributor pool.
- Plugin types via `napi-rs` Rust crates "just work" from the Bun host (Bun has near-Node-compatible N-API).
- Rust shim already does the cold-start optimization for fast-path commands.

**What it costs:**
- Bun must be installed on the developer's machine. This is a 50 MB system dependency. For new users, "install Bun, then install carbon" is two steps where one would be nicer.
- The Rust shim and TS layer are two implementations of the same logic that have to stay synchronised. Today that's manageable (the shim handles only `--version` and a few fast-paths) but as the CLI grows, the dual-impl tax grows.
- The CLI is not a single self-contained binary you can hand someone. Distributing it is "install Bun, then npm-install carbon-native" rather than "download `carbon.exe`."
- Operations work that wants to live outside the build pipeline (signer, publish, doctor) currently has no good home — it can't be in the Rust shim (today the shim is just for fast-paths, no real surface), and putting it in TS-on-Bun ties operations to the same heavyweight Bun process that runs builds.

**What comparable projects do:**
- **Vite**: TS-on-Node. Hugely successful. No native part. Vite users tolerate "you need Node installed."
- **Bun's own CLI**: a single Zig+C binary. No JS runtime dependency at the CLI level (it's the JS runtime for what it builds). 30 MB binary, fast cold-start.
- **Astro**, **Remix**, **Next.js**: all TS-on-Node. None of them have a native binary CLI.
- **Tauri**: pure Rust CLI. Single binary. Doesn't have a build-pipeline-in-JS problem because Tauri's build pipeline is mostly cargo + npm orchestration, not a hot loop.

**Effort to ship from current state:** zero. It already works. Effort to evolve it to the v1.0 surface (signer, publish, doctor) is moderate — you'd grow the Rust shim into a real CLI, with TS retained for build-pipeline duties. That's effectively Option D below.

## Option B: full Rust rewrite

Rewrite the CLI as a single Rust binary using `clap` for arg parsing and `tokio` for async. Ship as a self-contained `carbon.exe` (around 8–12 MB). Spawn Bun as a sidecar process when the build pipeline needs to run.

**What it buys:**
- Single binary distribution. `curl -fsSL https://carbon.example.com/install.sh | sh` produces a working CLI without any prerequisite. Same shape as `cargo`, `rustup`, `gh`, `terraform`.
- Direct access to the Rust ecosystem: `notify-rs` for file watching (better than chokidar), `aws-sdk-s3` for `carbon publish`, `ed25519-dalek` for `carbon signer`, `miette` for the structured error UX, `image`/`ico`/`icns` for `carbon icon`. Each of these is more mature in Rust than the JS equivalent.
- Cold-start is ~5 ms (vs Bun's ~30–80 ms baseline). Faster for repeated invocations.
- One-language codebase. Contributors don't have to context-switch between TS and Rust.

**What it costs:**
- Rewriting the existing TS work is 6–10 person-weeks. Most subcommands (`run`, `build`, `dev`, `init`, `plugin`) need to be re-implemented; the build-pipeline driving has to spawn Bun as a sidecar with IPC over stdio.
- The Bun sidecar pattern adds per-build overhead — every `carbon dev` rebuild spawns Bun, sends arguments, reads output. Spawn cost on Windows is around 50 ms; on macOS/Linux around 10–20 ms. That's per-rebuild overhead added to the warm-rebuild path.
- The build pipeline's TypeScript dual life: today the build pipeline IS Bun. With a Rust CLI, the build pipeline becomes "Bun, spawned by Rust" — debugging it gets harder, error messages cross a language boundary, log levels have to be plumbed through JSON-over-stdio.
- Contributor pool shrinks. JS developers can no longer touch CLI features without learning Rust.
- The "shouldn't I be able to just `pnpm install -g carbon`" instinct that JS developers have — true for every TS-on-Node CLI — fails. Distribution becomes a Rust-shape problem (cargo install, GitHub Releases, package managers per OS).

**What comparable projects do:**
- **Tauri**: pure Rust CLI. Successful. But Tauri's build pipeline is mostly cargo + npm orchestration, so the "Rust CLI spawning Node" pattern hurts less.
- **Deno's CLI**: pure Rust + V8. Single binary. Their build pipeline is also Rust-internal (the TS compiler is embedded), so they don't have a "Rust CLI calling out to a JS pipeline" pattern at all.
- **Cargo**: pure Rust. Single binary. Doesn't drive any non-Rust pipeline.
- **gh CLI**: pure Go. Single binary. Doesn't drive any pipeline.

**Effort to ship from current state:** L–XL. 6–10 person-weeks for the rewrite, plus 2–3 weeks of follow-up debugging the Bun-sidecar contract.

## Option C: full Zig rewrite

The user explicitly asked about this. Rewrite the CLI in Zig. Ship a single binary, smaller than Rust (around 3–5 MB) and faster to compile.

**What it buys:**
- Smaller binary. 3–5 MB vs Rust's 8–12 MB. Matters at the margin if you're going to embed the CLI into something else.
- Faster compile times for CLI development (Zig's compile is around 2–3× faster than rustc on equivalent code). Real DX win for anyone working on the CLI itself.
- Excellent C interop. If the CLI needs to call native libraries (libssl, libnotify, etc.), Zig's `@cImport` is cleaner than Rust's bindgen workflow.
- WASI/WASM cross-compile is a built-in Zig feature. Shipping a `carbon.wasm` for use in CI runners or browser-based dev tools is straightforward.
- `zig cc` is the cross-compiler. If the CLI is in Zig, "cross-compile carbon binaries from Linux to Windows" is a natural property.

**What it costs:**
- Rewriting from scratch in Zig is 8–12 person-weeks (similar to Rust but with a smaller standard library to lean on).
- The Rust ecosystem the CLI actually wants to use (notify-rs, aws-sdk-s3, ed25519-dalek, miette, clap, image/ico/icns) does not have Zig equivalents at maturity. You'd be writing a TOML parser, semver parser, glob library, and so on yourself, OR FFI'ing back to Rust crates — at which point you've made a Zig CLI that mostly calls Rust, and you're paying both costs.
- Zig is pre-1.0. ABI churn between Zig releases is real; major language changes still happen. Pinning a Zig version means committing to one for years; tracking new versions means re-validating everything.
- Contributor pool is **tiny**. Zig has a passionate community, but it's an order of magnitude smaller than Rust's, which is itself an order of magnitude smaller than TS's. "Nobody can contribute to the CLI" is a real risk.
- Plugin types via `napi-rs` Rust crates would need a C-ABI wrapper layer to be callable from Zig. Today they're directly callable from Bun.
- The startup-time advantage Zig has over Rust (3 ms vs 5 ms) is below the human-perception threshold. It is not a user-visible win.

**What comparable projects do:**
- **Bun**: written in Zig + C. Successful. But Bun is a JS runtime; the CLI is a thin shell on top. They're not solving the "Zig CLI driving a JS pipeline" problem; the pipeline is Zig.
- **Roc compiler**: written in Zig. Niche. Functional-language enthusiasts.
- **TigerBeetle**: written in Zig. Database. Different domain entirely.

There is no "Zig CLI for a TS/JS-flavoured framework" precedent that I can point to.

**Effort to ship from current state:** XL. 8–12 person-weeks for the rewrite, plus indefinite ongoing cost of maintaining a Zig codebase against a moving target language.

**Where Zig DOES make sense:** as the cross-compilation tool inside the CLI's build pipeline. `zig cc` is the cleanest cross-compiler available. Using `zig cc` to cross-build carbon-mini and plugins from any host to any host adds Zig as a *toolchain dependency* — `doctor` checks for it, the build pipeline shells out to it — without making it the language carbon code is written in. This is `09-distribution-and-updater/cross-compilation.md`. That's a separate decision from the CLI's host language.

## Option D: hybrid (grow the Rust shim into a real CLI shell, keep TS for the build pipeline)

This is the natural evolution of Option A. The Rust shim, today a fast-path-only thing, grows into the real CLI surface. It owns argument parsing, command dispatch, the operations verbs (`signer`, `publish`, `bundle`, `doctor`, `info`, `icon`), and direct access to Rust crates. The TS layer is retained as the *build engine* — when `carbon dev` or `carbon build` needs to run the pipeline, the Rust CLI calls into a long-running Bun process that drives Babel + Bun.build + the bytecode compiler + LZ4.

**What it buys:**
- The build pipeline stays in TS, where it has to be (Babel is JS, Bun.build is JS). No rewrite of the pipeline's hot loop.
- Operations verbs (signer, publish, bundle, doctor) get their natural home in Rust, with direct access to the relevant Rust ecosystem crates.
- Single-binary distribution becomes possible: ship `carbon.exe`. Bun is invoked as a sidecar but only for build-pipeline work; for `carbon signer`, `carbon doctor`, etc., no Bun is needed.
- Migration is incremental. Every operations verb you need can land in the Rust side independently. The TS side keeps doing what it already does well.
- Contributors who want to work on build-pipeline issues stay in TS. Contributors who want to work on operations stay in Rust. Less context-switching than a forced rewrite.
- Plugin type-generation, capability codegen, asset-pipeline tooling all live naturally in Rust where the syn-walking and TOML-parsing are mature.

**What it costs:**
- Two languages in the CLI codebase, indefinitely. Some code (argument parsing, error formatting) might want to live in both, with care to keep them in sync.
- The boundary between "Rust handles this verb" and "Rust delegates to Bun" needs to be clear and stable. If it shifts unpredictably, contributors don't know where to add a feature.
- The Bun-sidecar startup cost (one-time per `carbon dev` invocation, since Bun stays running for the dev session) is present but small — around 50 ms on Windows, ~20 ms elsewhere. Acceptable for `dev`, slightly less ideal for `build` (where you pay it once per build).
- The Rust binary grows; it's no longer a 3 MB shim, it's an 8–12 MB CLI.

**What comparable projects do:**
- **No exact precedent**, because the "JS-pipeline-driven framework with a Rust front-end" combination is unusual. Closest analogue: how Tauri's CLI works — it spawns Cargo and npm both, depending on what the verb needs, and the user perceives it as one tool.
- **Stripe CLI**, **GitHub CLI**, **Vercel CLI** are all single-language (Go, Go, JS respectively). They don't span languages because they don't drive a JS-only pipeline.
- **Deno's `deno_lint`**: Rust binary that calls into Deno runtime when needed. Same shape.

**Effort to ship from current state:** medium. The Rust shim already exists. Growing it to handle operations verbs is incremental work — each verb is 1–2 weeks. By the time you have signer + publish + doctor + info + icon + bundle, you've added maybe 8 weeks of work. The TS side stays as it is.

## Comparison table

| Dimension | A: TS+shim (current) | B: full Rust | C: full Zig | D: hybrid (grown shim) |
|---|---|---|---|---|
| Effort to evolve from today | 0 | 6–10 weeks rewrite | 8–12 weeks rewrite | 8 weeks incremental |
| Single-binary distribution | no (Bun required) | yes | yes | yes (Bun as sidecar for build only) |
| Build-pipeline integration | direct, in-process | Bun-sidecar, IPC-bound | Bun-sidecar, IPC-bound | direct (Bun is the build process), Rust dispatches |
| Cold-start (one-shot command) | 30–80 ms | 5 ms | 3 ms | 5 ms (Rust) or 50 ms (build-pipeline verbs) |
| Contributor pool | huge | medium | tiny | medium-large |
| Access to Rust crates | via napi-rs | native | via FFI to Rust (so paying both costs) | native |
| Access to JS ecosystem | native | sidecar | sidecar | direct for build, irrelevant for ops |
| Maintenance shape | grow shim incrementally | rewrite + maintain Rust | rewrite + maintain Zig + FFI to Rust | grow shim + keep TS for what TS is good at |
| Risk profile | very low | medium (rewrite) | high (Zig pre-1.0 + tiny pool) | low (incremental) |

## What the question really is

Stripping away the noise, the question is: **do you want a single self-contained CLI binary, and how much migration effort are you willing to spend to get there?**

If the answer is "I want a single binary and I'm willing to spend 6–10 weeks": Option B (full Rust). Cleanest end-state, biggest disruption.

If the answer is "I want a single binary and I'm willing to spend 8 weeks incrementally without disrupting the working build pipeline": Option D (hybrid grown shim). Most pragmatic.

If the answer is "I don't actually need a single binary; the Bun dependency is fine for now": Option A (status quo). Cheapest, most fragile long-term.

If the answer is "I want Zig specifically because of cross-compilation or aesthetic preference": Option C (full Zig). High cost, narrow gain — and the cross-compilation argument is better solved by using `zig cc` as a tool inside any of the other options, not by writing the CLI in Zig.

## Prior-art summary by precedent

If you index this decision by "which other framework's CLI shape do I want to match":

- **Want to match Vite/Astro/Next.js**: Option A (TS only).
- **Want to match Tauri**: Option B (full Rust).
- **Want to match Bun**: Option C (full Zig). Note: Bun's CLI works because the rest of Bun is also Zig. We don't have that.
- **Want to match nothing in particular and optimise for incremental progress**: Option D (hybrid grown shim).

## My recommendation if you want one

You said don't choose for you, so I won't. But I'll flag where I'd lean: Option D is the lowest-risk path to a single-binary CLI, because it doesn't require throwing away what works. Option B is what you'd pick if you valued long-term simplicity over migration risk. Options A and C are unlikely to be where you'd land — A leaves the "no single binary" wart unfixed, C pays an enormous cost for a tiny win.

But the trade-offs are real and the choice is yours. When you've decided, tell me, and I'll write the consequences across the rest of this epic and into `02-binary-size-and-cold-start/` (where the kernel-extraction work depends on the build pipeline shape) and `09-distribution-and-updater/cross-compilation.md` (where the Zig-as-cross-compiler decision sits).

## Open sub-questions, downstream of this

Whatever option you pick, these need answers next:

1. If you go B or D, **how is the Rust crate organised?** One `cli` crate or workspace of `cli-core`, `cli-signer`, `cli-publish`, etc.?
2. If you go A, B, or D, **does Bun ship bundled in the CLI artifact or as a separate prereq?** Bundling means a 50 MB CLI; not bundling means "you also need Bun installed."
3. **How is the CLI itself updated?** `carbon self-update`? Distribution-channel-based (homebrew, scoop)? GitHub Releases only?
4. **What's the minimum supported OS for the CLI?** Windows 10? Windows 11? macOS 12? Ubuntu 22.04?

These can wait until you've picked a host language.

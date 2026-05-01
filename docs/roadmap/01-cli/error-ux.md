# Error UX

How errors are presented to the developer. This is the difference between "the CLI feels professional" and "the CLI feels like a hobby project." It's also a place small effort produces visible quality — most CLIs have bad error UX, so a good one stands out.

This file describes the error-presentation layer of the CLI: what errors look like, what the structured-error system is, how `--json` mode handles errors, and what kinds of error need to be rare.

## The principle

Every error a developer can hit must:

1. Have a stable error code (`Cnnnn`).
2. Have a clear human-readable message.
3. Point at a specific file and location when applicable.
4. Suggest the next step or link to a remediation page.
5. Be machine-parseable in `--json` mode.

A developer who hits any error should be able to: read it, understand what happened, know where to look, and either fix it or paste it into a search engine and find the remediation. Errors that fail any of those tests are bugs in the error UX, not just unhelpful messages.

## The structured-error format

Each error has these fields:

```
code: Cnnnn (4-digit code, prefix C)
severity: error | warning | hint
title: short one-line description
message: full description with context
location: { file, line, column, range }   // optional
source_excerpt: a few lines around `location`   // optional
remediation: { url, action }   // optional
chain: [{ code, message, location }, ...]   // optional, for "caused by" trails
```

In TTY mode, this renders as the miette-style block:

```
error[C0234]: capability fs.read declared but not granted

   ╭─[src/storage.ts:42:8]
   │
40 │ async function loadConfig() {
41 │   await using f = await fs.open("./config.json");
42 │              ^^^^^^^^ capability fs.read referenced here
43 │   const text = await f.readToEnd();
44 │ }
   ╰─

The plugin carbon-fs declares the capability fs.read as required, but
your carbon.toml does not grant it. The lockfile drift detector caught
this before runtime.

To fix, run:
  carbon plugin sync

Or manually update carbon.toml:
  [plugins.carbon-fs]
  capabilities = ["fs.read"]

For more help: https://docs.carbon.example.com/troubleshooting/C0234
```

In `--json` mode, the same content as a JSON object on stdout (one error per line, like cargo's `--message-format=json`).

## The error-code numbering

Codes are namespaced:

- `C0xxx` — CLI itself (argument parsing, project resolution, plugin commands)
- `C1xxx` — Build pipeline (Babel, Bun.build, bytecode, asset)
- `C2xxx` — Capability/security (lockfile drift, missing grants, signature failures)
- `C3xxx` — Plugin system (ABI mismatch, manifest invalid, lockfile inconsistent)
- `C4xxx` — Distribution (signing failures, notarization, publish errors)
- `C5xxx` — Runtime (bytecode load fail, plugin load fail, panic) — printed by the running kernel, not by the CLI directly
- `C9xxx` — Catastrophic (internal bugs, "this should never happen")

Each code has a permanent URL: `https://docs.carbon.example.com/troubleshooting/Cnnnn`. The URL doesn't 404 even if the docs reorg.

## How errors are categorised

Three severity levels:

**Error** — the operation cannot proceed. Always prints. Always exits non-zero (unless the operation is `dev` or another long-lived loop, in which case the operation continues but the build is broken).

**Warning** — the operation can proceed but something looks wrong. Always prints. Does not affect exit code in normal mode. With `--strict`, warnings become errors.

**Hint** — informational suggestions, never affects exit code, only prints with `--verbose` or `--show-hints`. The "you might want to enable X" suggestions.

## What error UX looks like in `dev` mode

In `carbon dev`, errors are printed to the terminal where dev is running. They don't kill the dev session — the dev loop catches the error, prints it, and waits for the next file change to retry.

For build-pipeline errors (a TSX file failed to compile), the error block is printed, dev continues. The kernel doesn't restart; the previous successful bundle stays loaded. (So the running app keeps working; you just don't see the change you tried to make.)

For runtime errors (the JS app threw), the error is printed to dev's terminal AND to the inspector socket (per `10-devtools-and-testing/`). Optionally — v1.1 work — an error overlay JSX component is mounted in the running window itself, so you see the error without alt-tabbing.

For plugin-load errors (a plugin failed signature verification, etc.), the error is printed and the plugin is marked quarantined. The dev session continues without that plugin loaded; the developer sees what's broken.

## What error UX looks like in `build` mode

`carbon build` errors are fatal. The build exits with a non-zero code. The error block is printed. CI consumes the exit code and stops.

In `--json` mode, errors are JSON lines on stdout, with a final summary line: `{"ok": false, "errors": 3, "warnings": 1}`. Tools like GitHub Actions use this for inline annotations on the PR.

## The "this should never happen" category

`C9xxx` is for internal panics — things that mean carbon-native itself is broken, not the user's code. These print:

```
internal error[C9001]: bytecode compiler produced invalid output

This is a bug in carbon-native, not in your code. Please file an issue at
https://github.com/carbon-native/carbon/issues/new with the diagnostic
information above and the contents of:
  ./.carbon/cache/diagnostic-2026-04-29-...txt

The dev session has been kept running with the previous successful build.
```

Crucially: a C9xxx error tells the user it's our fault, not theirs. And it produces a diagnostic dump file with full context (versions, the offending input, sanitised state) that they can share. The dump file lives in `.carbon/cache/` and is automatically excluded from VCS.

## Source-code context in error messages

Build-pipeline errors should always show source context — the line the error is on plus a few lines before and after. This is the part that requires effort but pays off massively.

For TSX errors:

```
error[C1234]: type mismatch

   ╭─[src/components/Header.tsx:18:32]
   │
16 │ function Header(props: HeaderProps) {
17 │   const [title, setTitle] = createSignal("");
18 │   return <View>{props.userId.toUpperCase()}</View>;
   │                              ^^^^^^^^^^^^^ string method called on number
19 │ }
   ╰─

props.userId is typed as number (defined at types/User.ts:5),
but toUpperCase() is a string method.
```

The miette crate (Rust) does this elegantly. For the JS side of the pipeline, we can use the same primitives — the source-map composition (`05-build-pipeline/incremental-graph.md`) gives us the original file and column, and we render with the same shape.

## Errors with chained causes

Sometimes an error has a "caused by" chain. Make it visible:

```
error[C4001]: failed to publish app

caused by[C4012]: notarization rejected by Apple
caused by[C4011]: missing entitlement com.apple.security.network.client
caused by[C4010]: hardened runtime requires explicit entitlement declaration
```

Each level in the chain is its own structured error with its own code. The chain is rendered as nested blocks in TTY mode and as a JSON array in `--json` mode.

## Per-platform error handling

Some errors are platform-specific:

- **Windows: WiX missing**: print Chocolatey install command and download URL.
- **macOS: Developer ID not trusted**: explain how to add Apple's intermediate cert.
- **Linux: appimagetool not found**: print the GitHub Releases URL.

Each platform-specific error has its own `Cnnnn` and remediation page. They're not shoehorned into generic codes.

## What we do NOT do

- **No "stack trace dumps" by default.** Stack traces are noise to the developer 99% of the time. They're available with `--debug` for when we need them. The default error block does not include them.
- **No emoji or ASCII art unless they convey information.** A red ✗ or a green ✓ at the start of a line conveys severity at a glance and is fine. A unicorn for "build succeeded" is not.
- **No colour in `--no-color` mode or when stdout is not a TTY.** Detect with `isatty(stdout)`. Respect `NO_COLOR` env var (the de facto standard).
- **No reflow / hard-wrapping of error messages in `--json` mode.** JSON consumers parse the full string; we don't truncate.
- **No "error: see logs at .../" without including the relevant lines inline.** If a log file is the only place to find the error, that's a UX failure.

## Implementation strategy

In Rust (whichever option from `language-choice.md` lands as Rust): use `miette` directly. Define an enum of all `Cnnnn` codes; each variant carries the location and chain. miette renders.

In TypeScript: use a hand-written renderer that produces the same shape as miette's. The crate exists (`@miette/error-format` or similar); failing that, write our own — it's a few hundred lines.

For the cross-language case (CLI in Rust, pipeline in TS), the pipeline emits errors as JSON on its event stream (per `build-pipeline-integration.md`); the CLI renders them with the Rust miette. This means the JS pipeline needs to produce errors in a structure miette can consume. That structure is documented in `05-build-pipeline/error-format.md` (TBD; not its own file yet, lives inside this one for now).

## v1.0 catalog

By v1.0 we should have the catalog of error codes documented:

- Every code has a docs page.
- Every code has at least one test that exercises it.
- New codes are added with PRs that include the docs page.
- The list of codes lives at `https://docs.carbon.example.com/error-codes/` (also generatable from source via `cargo run --bin gen-error-docs` or similar).

## What's deferred

- **Error overlay in the running window** during `dev` mode. v1.1 work; depends on the JS framework primitives (`08-framework-layer/`) being able to render an error overlay.
- **Error grouping** ("you have 5 errors of code C1234, click to expand"). UX nicety, not v1.0.
- **Inline editor diagnostic surfacing** (LSP / tsserver plugin reporting carbon errors directly in VS Code). That's the territory of `10-devtools-and-testing/tsserver-plugin.md`. The CLI's role is to produce the structured errors; the editor extension consumes them.

## Open sub-questions

1. **Do warnings affect CI exit codes by default?** I'd say no (warnings don't break builds), with `--strict` to opt in. Tauri does this; cargo does this.
2. **How chatty is `dev` mode by default?** Print successful builds? Print only errors? My instinct: print "build complete (123 ms)" on success, full error block on failure. Stripped-down progress for cache-hit fast paths.
3. **`Cnnnn` numbering: dense or sparse?** Dense (next-available) is easier; sparse (categorise by hundreds) is more navigable. Probably sparse — `C0xxx` for CLI, `C1xxx` for pipeline, etc., with gaps inside each range.
4. **Localisation?** v1.0 is English-only. v2 might want localised error messages for non-English markets. The structure supports it (the `Cnnnn` is the stable identifier, the message is localised text), but we don't ship translations for v1.

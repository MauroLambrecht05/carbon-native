# 01 — CLI

The command-line tool a developer uses every day. `carbon create my-app`, `carbon dev`, `carbon build`, `carbon publish`. This is the surface that mediates between the developer's editor and everything else carbon-native does. It's how someone discovers carbon-native exists, decides whether to keep using it, and eventually ships an app to users.

## Why this is its own epic

Two reasons. First, the CLI is the developer's *only* interface to carbon-native. They never touch the kernel directly; they never touch the plugin loader; they never touch the bundle compiler — those are all hidden behind CLI commands. If the CLI is bad, every other thing in the project is invisible behind it. Second, the CLI is itself a piece of software with its own architectural choices: what language is it written in, how does it talk to the build pipeline, how does it ship updates of itself, how does it handle errors, how does it integrate with editors.

Today the CLI is partially built. There's a TypeScript-on-Bun entrypoint at `cli/src/index.ts` plus a thin Rust shim at `cli/rust/src/main.rs` that handles cache-hit fast-paths. The subcommands `run`, `build`, `dev`, `init`/`new`, and `plugin` exist in basic form. The commands that production needs — `signer`, `publish`, `bundle`, `doctor`, `info`, `icon`, `completions` — do not exist yet.

## What this epic covers

The CLI epic includes everything related to the command-line surface: what language it's written in, what verbs it has, how it integrates with the build pipeline, how it handles errors, how it ships completions, and how it produces installers. It does NOT cover what the build pipeline itself does inside (`05-build-pipeline/` covers that), or what the plugin system looks like (`03-plugin-system/`), or how distribution works at the OS-installer level (`09-distribution-and-updater/`). The CLI is the orchestrator; the orchestrated systems are other epics.

## Files in this epic

The most important file in this epic is the language-choice decision, because every other choice depends on it.

- **`language-choice.md`** — **CHOICE.** What language is the CLI written in? Today it's a TS-on-Bun + Rust shim hybrid. The options are: stay hybrid, go full Rust, go full Zig, go full TS. The cost-and-benefit analysis lives here.
- **`command-surface.md`** — What verbs ship in v1.0. The non-negotiable set, the v1.1 set, the v2 set, the things people propose that we explicitly do not ship.
- **`dev-loop.md`** — `carbon dev` end-to-end: file watching, change detection, build pipeline triggering, HMR signaling, error display in the developer's terminal. The behaviour we're committing to and the latency targets we're hitting.
- **`doctor-and-diagnostics.md`** — `carbon doctor` and `carbon info`. What they check, what they print, the strict no-auto-download rule, how they map to remediation pages.
- **`signer-and-publish.md`** — `carbon signer generate/sign/verify` and `carbon publish app`. The keys they manage, the formats they produce, how they integrate with cloud HSMs, how they hand off to the updater pipeline in `09-distribution-and-updater/`.
- **`plugin-subcommands.md`** — `carbon plugin create/add/remove/sync/build/publish`. How plugin authoring and consumption work from the CLI's point of view. This is the developer-facing entry to most of `03-plugin-system/`.
- **`build-pipeline-integration.md`** — How `carbon build` and `carbon dev` actually invoke Bun + Babel + the bytecode compiler + LZ4. Where the boundaries are between the CLI and the build pipeline. This is connective tissue between the CLI epic and `05-build-pipeline/`.
- **`error-ux.md`** — How errors are presented. The `Cnnnn` error code system. The `--json` mode for tooling. Remediation links. The miette-style structured error story.
- **`completions-and-icons.md`** — `carbon completions <shell>` and `carbon icon`. The small but mandatory polish utilities.

## What's deliberately not in this epic

- **The actual content of what the build pipeline does** — that's `05-build-pipeline/`. The CLI epic is about the CLI driving the pipeline; the pipeline epic is about what the pipeline does once driven.
- **The plugin distribution format** — that's `03-plugin-system/distribution-format.md`. The CLI epic is about the *commands* (`carbon plugin add <thing>`); what `<thing>` actually is and what bytes ship is a plugin-system topic.
- **The OS installer formats** — that's `09-distribution-and-updater/installer-formats.md`. The CLI epic is about `carbon publish` and `carbon bundle`; the actual MSI/NSIS/DMG specifics live in the distribution epic.
- **The updater protocol** — that's `09-distribution-and-updater/updater-protocol.md`. The CLI hands off; the updater is its own thing.
- **DevTools wire protocol** — that's `10-devtools-and-testing/cdp-shape-question.md`. The CLI starts a `dev --inspect` server; the protocol details are devtools-epic.

## Reading order

If you want to make any decision in this epic, start with `language-choice.md`. Most other files reference it.

If you're trying to understand the v1.0 surface holistically, read `command-surface.md` first, then drill into specific verbs.

If you're focused on production-readiness, read `signer-and-publish.md` plus `doctor-and-diagnostics.md` plus `error-ux.md` — those three together describe the gap between "the CLI works" and "the CLI is shippable."

## Status snapshot

Working today: `run`, `build`, `dev`, `init`/`new`, `plugin` (partial). TS-on-Bun entrypoint plus Rust shim. Build pipeline integration is functional but slow (1–3 seconds cold, no warm cache).

Missing today: `signer`, `publish`, `bundle`, `doctor`, `info`, `icon`, `completions`, `migrate`, `audit`, `preview`. No structured error system. No `--json` output. No editor integration story. No CLI completion installation flow.

The biggest open decision is `language-choice.md`. The biggest pile of missing work is the production verbs (signer/publish/doctor). The biggest opportunity for impact is the dev-loop work that ties into the build cache from `05-build-pipeline/` — getting warm rebuild from "a few seconds" to "feels instant" is what most developers will judge the project by.

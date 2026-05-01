# Command surface

What verbs ship in v1.0. What verbs ship in v1.1. What verbs ship in v2. What verbs people propose that we explicitly do not ship. This file is the menu. It does not pre-decide which verbs you must include — it tells you which ones can't be skipped, which ones could be deferred, and which ones are bad ideas.

## The non-negotiable v1.0 set

These are the verbs the project literally cannot ship without. Each has a dedicated file in this epic explaining what it does and how it works.

| Verb | What it does | Why it's non-negotiable | File |
|---|---|---|---|
| `create` (or `new`) | Scaffold a new project from a template | Without it, the developer has no on-ramp. The first command anyone types. | `command-surface.md` (this file) covers the templates question; `15-documentation-and-onboarding/templates-strategy.md` covers what templates ship. |
| `dev` | Run the project in development mode with hot reload | The dev loop. Where the developer spends most of their time. | `dev-loop.md`. |
| `build` | Produce a release artifact (the kernel + bundle, ready to be packaged) | Without it, you can't ship anything. | `build-pipeline-integration.md`. |
| `bundle` | Package a built artifact into an OS installer | Separated from `build` because CI matrices want to do build and bundle on different machines (build on Linux, sign on Windows). | `signer-and-publish.md` (and `09-distribution-and-updater/installer-formats.md` for installer specifics). |
| `info` | Print the host's relevant information: OS, carbon version, toolchains found, plugin versions, ABI version | The first thing someone pastes into a bug report. | `doctor-and-diagnostics.md`. |
| `doctor` | Run a comprehensive pre-flight check: every toolchain, every certificate, every credential, every config | The "is my environment sane" command. Distinguishes carbon-native from frameworks where the developer has to reverse-engineer why their build broke. | `doctor-and-diagnostics.md`. |
| `signer generate/sign/verify` | ed25519 keypair generation, signing artifacts, verifying signatures | Without it there's no signed releases. Plugin signing also depends on this. | `signer-and-publish.md`. |
| `publish app` | Upload a built+bundled+signed artifact to a release destination, generate the updater manifest | Without it, the updater pipeline (`09-distribution-and-updater/updater-protocol.md`) has no source. | `signer-and-publish.md`. |
| `plugin create/add/remove/sync/build` | Plugin authoring and consumption | Plugin ecosystem is half the framework's value. | `plugin-subcommands.md`. |
| `icon` | Generate the multi-format icon set (ICO/ICNS/PNG) from one source | Required for installer bundling. Separated because it's used as a one-shot before `build`. | `completions-and-icons.md`. |

That's ten verbs (counting `signer` and `plugin` as families with subverbs). Plus the global flags `--help`, `--version`, `--json`, `--no-color`, `--verbose`, `--quiet`. Anyone who shipped a CLI in 2024 expects all of these.

## The v1.1 set (worth shipping but can wait)

These could plausibly slip past v1.0 without breaking anyone:

| Verb | What it does | Why it can wait |
|---|---|---|
| `completions <shell>` | Print shell completions for bash/zsh/fish/PowerShell | Power-user feature. Most users don't notice it. Trivial when it lands. |
| `preview` | Build for release and run the result locally (vs `build` which only builds, and `dev` which uses dev-mode) | Useful for "is the release build broken?" verification. Not blocking. |
| `audit` | List the current capability surface used by the app, with file:line references | Useful for security review. Already implied by `04-security-and-capabilities/capability-codegen.md`'s lockfile diff, but a CLI command that prints it is nicer than reading the lockfile by hand. |
| `migrate from-tauri` | Best-effort port of a Tauri 2 project to carbon-native (config translation, capability translation, plugin substitution where possible) | Real value for adoption, but only if there's a Tauri user wanting to migrate. PR magnet but not a v1.0 blocker. |
| `plugin publish` | Upload a built plugin to a registry or the per-publisher static-file index | Depends on the plugin marketplace shape (`03-plugin-system/marketplace-shape.md`). v1.0 ships URL+sha install; `plugin publish` is for the v1.5+ marketplace. |

## The v2+ set (worth thinking about, not committing to)

These are real ideas but each deserves "do we even want this?" debate before ship:

- `record` / `replay` — record a session for deterministic replay. Connects to the determinism question in the v4 source material (which we mostly killed in `14-ai-and-tooling/`). Not happening soon.
- `bench` — first-class performance benchmarking. Belongs in `16-performance-baselines/` more than the CLI; a `bench` verb is just a frontend for it.
- `inspect` — interactive command-line inspector (vs the GUI inspector in `10-devtools-and-testing/`). Niche.
- `serve` / `host` — turn a built carbon-native app into a remote-renderable thing for thin-client setups. Speculative.

## Things people propose that we do not ship

These come up in the source material and we should not ship them:

- **`carbon up` / `carbon update`** for self-updating the CLI. Use the package manager the developer used to install carbon (`pnpm`, `cargo`, `homebrew`, `scoop`, etc). A self-update verb is a security footgun and a permission-elevation problem (admin on Windows, etc.). Skip.
- **`carbon login` / `carbon logout` / `carbon whoami`** for cloud-account integration. We are not a cloud service. There is no carbon account. If we eventually ship a registry, registry credentials live in `~/.carbon/credentials` (managed by the OS keychain), and the verbs to manage them are `plugin login` (scoped to the plugin context), not a top-level identity verb.
- **`carbon analytics` / telemetry verbs**. We are not collecting telemetry. There is nothing to manage.
- **`carbon ai <thing>`** for AI codegen of carbon code. See `14-ai-and-tooling/`. The DSL being LLM-friendly is *strategic optionality* — the framework team does not ship AI tooling.
- **`carbon mobile dev` / `carbon ios build`**. Mobile is `12-mobile-migration/` and explicitly not in v1. If/when mobile lands, the question of how it surfaces in the CLI is decided then.

## The subverbs question

Some verbs have multiple subcommands:

- `signer { generate, sign, verify, rotate, list-keys }`
- `plugin { create, add, remove, sync, build, publish, list, info }`

The question: do these stay as subverbs, or get flattened into top-level commands like `carbon-signer-generate`?

**Subverbs.** This matches every other CLI in the same ecosystem (cargo, gh, kubectl, terraform). The flat-command pattern is C++-era ergonomics and we're not C++.

## Templates question (in `create`)

`carbon create` needs to scaffold something. What templates ship in v1.0?

This is at the boundary between this epic and `15-documentation-and-onboarding/templates-strategy.md`. The detailed answer lives there. The CLI epic's commitment is: `carbon create my-app` is interactive (asks questions), produces a working project that runs immediately with `carbon dev`, and includes one well-commented example.

Three templates is the right number for v1.0:

1. **`minimal`** — bare carbon app, no plugins, JSX + Solid + tiny-skia.
2. **`with-plugin`** — minimal app plus `@carbon/plugin-clipboard`, demonstrating the plugin install + capability declaration + native call flow.
3. **`devtool`** — the kind of app most people building on carbon-native today are building: a small developer utility (a JSON formatter, a regex tester, a clipboard history viewer).

A fourth — **`dashboard`** — was in the source material; it's a multi-window app demonstrating per-window state. Useful but probably v1.1, since multi-window is itself not the v1.0 default.

## The `--json` flag

Every verb that produces output must support `--json`. Tooling consumes machine-readable output; humans consume the default. If a verb errors, JSON output puts the error in `{"ok": false, "error": {...}}` rather than to stderr. This is what `gh`, `terraform`, `cargo` all do, and tooling around carbon will quickly need this.

## The `--quiet` and `--verbose` flags

`--quiet` is for CI: no progress bars, no spinners, only structured logs and final result. Default is "interactive" (progress bars OK).

`--verbose` is for debugging: print every plugin resolution, every Babel transform, every signature check. Equivalent to `RUST_LOG=debug` in the underlying tooling.

`-vvv` style "more verbose" levels: not in v1. One flag is enough. People who need ultra-verbose use the underlying env vars.

## What comparable projects ship

A quick sanity check against framework neighbours:

**Tauri 2.x CLI**: `init`, `dev`, `build`, `bundle`, `icon`, `signer`, `info`, `migrate`, `inspect`, `add`, `plugin {init,new,android,ios}`, `mobile`. About 12 top-level verbs, plus mobile-specific subcommands.

**Vite**: `create`, `dev`, `build`, `preview`, `optimize`. Five verbs. JS-only ecosystem can be small because npm handles everything else.

**Cargo**: about 30 verbs. Rust ecosystem expects big CLI surfaces.

**Bun**: `init`, `install`, `add`, `remove`, `update`, `link`, `unlink`, `run`, `dev`, `build`, `test`, `create`, `upgrade`, `pm`, `x`, etc. ~25 verbs. Bun acts as runtime + package manager + build tool.

We are closer to Tauri's shape than Vite's or Cargo's. v1.0 with around 10 verbs is appropriate. We should not feel the need to match Cargo's surface.

## What's not in the v1.0 set that I want to flag

Two things that aren't in the v1.0 list above but might want to be, depending on how much polish you're willing to invest:

**Project scaffolding from arbitrary URLs.** `carbon create my-app --template https://github.com/user/template`. Tauri does this. It's not strictly necessary for v1.0, but it's the pattern by which a community can share starter projects without us curating. Low cost. Plausible v1.0 inclusion.

**`carbon clean`** — wipe build caches, downloaded plugin binaries, etc. Tauri has it; cargo has it. Useful to recover from "my build is acting weird, blow it away." Probably v1.0 because it's tiny.

If you want to add either, tell me and I'll move them to the non-negotiable set.

## What this epic delivers, summarised

By v1.0, the CLI ships ten verbs (twelve counting subverbs) with the global flags and `--json` support. The work involved in actually building each is in the dedicated files in this epic. The total effort, summed across `dev-loop.md` + `doctor-and-diagnostics.md` + `signer-and-publish.md` + `plugin-subcommands.md` + `build-pipeline-integration.md` + `error-ux.md` + `completions-and-icons.md` + the consequences of `language-choice.md`, is on the order of 12–16 person-weeks depending on the language choice.

That's the v1.0 CLI surface. After v1.0 we can grow it (`audit`, `preview`, `migrate from-tauri`) without re-architecture.

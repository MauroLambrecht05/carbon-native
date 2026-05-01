# carbon-native — Roadmap

This folder is the working roadmap for taking carbon-native from where it is today (~v0.1) to a credible v1.0 and beyond. It is organised around **initiatives**, not feature lists.

## What an initiative is here

An initiative is a coherent body of work that has a beginning, an end, and a question shape. "Cut the kernel from 6.3 MB to 1.5 MB" is an initiative. "Decide whether we ship to mobile, and if so when and how" is an initiative. "Stabilise the plugin ABI so external authors can build against us" is an initiative. Each initiative gets its own folder.

Inside an initiative folder you'll find two kinds of files:

1. **Decision briefs** (most of them). These explain one feature or one decision in plain language: what it is, why it matters, where carbon-native is right now, what the realistic options are, what each option buys you, what each option costs, what comparable projects (Tauri, Electron, Flutter, VS Code, etc.) have done. **Decision briefs that involve a real choice end with the question and the options laid out — they do not pre-decide for you.**
2. **Feature briefs**. These describe a single feature in enough detail that you can decide whether you want it, when you want it, and what shipping it would involve. Less open-ended than decision briefs.

Both kinds are written for you to read and make calls on, not for an engineer to copy-paste from.

## How to read this folder

Read in this order if you're starting fresh:

1. **`00-the-frame/`** — what carbon-native is, what it explicitly is not, the five bets the whole project rests on. Everything else makes sense only if this is settled. If you disagree with anything here, the rest of the roadmap is wrong for you and we should rebuild from those disagreements.
2. **`01-cli/`** through **`05-build-pipeline/`** — the foundation. You can't ship anything without a working CLI, a kernel that fits the budget, a plugin system, a security story, and a build pipeline.
3. **`06-dsl/`** through **`08-framework-layer/`** — the developer-facing surface. These shape what writing a carbon-native app actually feels like.
4. **`09-distribution-and-updater/`** through **`11-stdlib/`** — what the user receives. Installers, updates, components, plugins.
5. **`12-mobile-migration/`** through **`14-ai-and-tooling/`** — the "do we even do this?" initiatives. Each is an open question rather than a feature plan.
6. **`15-documentation-and-onboarding/`** and **`16-performance-baselines/`** — the long-tail commitments that turn a working project into a credible one.

## Index of epics

| # | Epic | Shape | Single-sentence summary |
|---|---|---|---|
| 00 | The frame | Context | What carbon-native is and isn't, and the bets the whole roadmap rests on. |
| 01 | CLI | Build initiative | The command-line tool a developer actually uses every day; language choice, commands, dev loop. |
| 02 | Binary size & cold start | Build initiative | Get the kernel from 6.3 MB (where it is now) to under 1.5 MB (where it has to be). |
| 03 | Plugin system | Build initiative | Stabilise the ABI, lifecycle, distribution, and language surface so external authors can build against carbon. |
| 04 | Security & capabilities | Build initiative | Make capability codegen the differentiator vs Tauri/Electron — without breaking the perf story. |
| 05 | Build pipeline | Build initiative | Babel + bundler + cache + HMR + types: get warm rebuild under 50 ms and cold under 5 s. |
| 06 | DSL | Decision initiative | What stays, what dies, what changes shape — the language extension's future. |
| 07 | Renderer | Build initiative | Commit to tiny-skia and pay the bills it produces (text shaping, accessibility, damage tracking). |
| 08 | Framework layer | Decision initiative | Layer extensions on Solid, or build our own (Char) replacement? |
| 09 | Distribution & updater | Build initiative | Signed installers, updater, rollback, channels — the user-receives side of the product. |
| 10 | Devtools & testing | Build initiative | Inspector, CDP wire shape, tsserver plugin, Vitest integration, snapshot testing. |
| 11 | Stdlib & first-party plugins | Build initiative | What components ship in the box; what plugins we curate as canonical. |
| 12 | Mobile migration | Decision initiative | Do we ship to iOS/Android? When? At what shape? Or never? |
| 13 | Web migration | Decision initiative | Render-only WASM target — playground, embeds, or skip entirely? |
| 14 | AI & tooling | Decision initiative | How much AI tooling do we build first-party vs leave to the ecosystem? |
| 15 | Documentation & onboarding | Build initiative | Docs site, tutorial, templates, the migrate-from-tauri path. |
| 16 | Performance baselines | Build initiative | What we measure, how we gate it in CI, what we promise users. |

## Cross-cutting things that are deliberately not their own epic

A few topics influence many epics but don't form an epic of their own. They live inside the epic where they primarily belong, with cross-references where needed:

- **Language additions** (Zig, alternative scripting languages, MessagePack on the wire). These are touched in the relevant epic — Zig as a CLI cross-compilation tool lives in `01-cli/` and `09-distribution-and-updater/cross-compilation.md`; MessagePack lives in `05-build-pipeline/` and `03-plugin-system/`. There is no "languages" epic because a language addition is never an initiative on its own — it's always in service of something.
- **Guardrails / "things we never do"**. Each epic's README lists the guardrails that apply to that epic. The full list isn't centralised because guardrails without context aren't actionable.
- **Versioning policy**. Lives inside `03-plugin-system/versioning-policy.md` (because that's where ABI versioning bites hardest), with shorter notes in `05-build-pipeline/` and `01-cli/`.

## How to use this in conversation

When you want to make a call on something, point me at the file: "decide `06-dsl/draw-blocks-question.md`" or "I'm going with option B in `01-cli/language-choice.md`, write up the consequences." I'll then update the affected files, mark the decision in the epic's README, and propagate consequences to other epics that depended on the choice.

When something is wrong or you want a different framing, tell me which file and what's off about it. The roadmap is a living document; nothing here is meant to be final until you say it is.

## What's in `_archive/`

`_archive/00-triage-synthesis.md` is the previous attempt at this — a single big file with all the analysis from seven parallel agents. It's preserved because the per-source-doc index at the end of it is genuinely useful for auditing that nothing in the original `carbon-ideas/` dump got dropped silently. Don't read it as the roadmap; read this folder instead.

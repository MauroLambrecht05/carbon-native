# Choice: when (or whether) do we ship a standalone LSP?

The tsserver plugin in `tsserver-plugin.md` covers VS Code, Cursor, Windsurf, recent JetBrains IDEs, and anything else that loads tsserver plugins. That's somewhere around 90-95% of the JavaScript developer market by editor share. The remaining 5-10% — Helix users, Zed users (pre-extension-system maturity), Neovim users with minimalist setups, Sublime Text users with the LSP client, JetBrains' older non-tsserver flow, the Emacs LSP-mode crowd — gets nothing without a separate Language Server Protocol implementation.

The question is when the standalone LSP ships, or whether it ships at all. This file lays out the options. **It does not pre-decide.** Tell me which option you're picking and I'll write the consequences across this epic and into `15-documentation-and-onboarding/` (where editor-setup docs live) and `01-cli/command-surface.md` (where `carbon lsp` would be added if shipped).

## The most important thing in this file

Before any of the per-option discussion: **the diagnostics engine is one library, not three or four.** The same logic that runs at Babel-time, at tsserver-plugin time, at LSP time (if there is one), and at CI-lint time has to live in exactly one place. Multiple copies of "what counts as a `@needs` drift" is the failure mode that turns "drift detection works" into "drift detection works in two of the four places, depending on which tool you ran most recently."

ESLint made the opposite mistake. ESLint's rule engine, IDE-side ESLint integrations, the `eslint-plugin-*` ecosystem, and various `eslint-config-*` setups have spent over a decade slowly diverging on what some rules actually mean. Different versions of `eslint-plugin-react` disagree with the core ESLint engine about whether some patterns are errors. Different IDE plugins format the same error differently. The result is a mature, popular, deeply-fragmented tool whose users have given up on consistency. The carbon-native equivalent — Babel says one thing about `@needs` drift, tsserver says another, the LSP says a third, CI-lint says a fourth — would be worse, because we own all four endpoints and there's no excuse for them to disagree.

The fix is architectural. **One library**, written once, called from each tool. Probably TypeScript (because the Babel pass is TS, the tsserver plugin is TS, the diagnostics-engine library exporting from TS to LSP and back is the path of least resistance). Each call site is a thin wrapper that knows its host's I/O conventions (tsserver's diagnostic protocol, LSP's diagnostic protocol, Babel's error throw) and delegates the actual rule logic to the engine.

This is true regardless of whether the standalone LSP ever ships. Even with just Babel + tsserver + CI lint as call sites, the shared engine is the right architecture. The LSP question is about whether to add a fourth call site, not whether to organise the existing three correctly.

The CI test for the engine is "run each rule through all call sites with the same input, assert identical output." Set this up the day the engine first exists.

## What the LSP would do

A standalone LSP is a Node.js (or Rust, or whatever) binary that speaks the Language Server Protocol over stdio. Editors that have LSP clients connect to it. The LSP wraps the same diagnostics engine the tsserver plugin uses, plus its own front-end for the LSP-side responsibilities:

- **Document synchronisation** — track open/changed/closed files via LSP's `textDocument/didOpen`, `didChange`, `didClose` messages.
- **Diagnostics** — push `textDocument/publishDiagnostics` whenever the engine produces a result.
- **Completion** — respond to `textDocument/completion` with plugin-name and command completions.
- **Hover** — respond to `textDocument/hover` with command signatures and doc strings.
- **Goto-definition** — respond to `textDocument/definition` with the plugin source location.
- **Configuration** — read `carbon.toml`, the lockfile, and plugin manifests from the workspace.

Most of this is the same logic the tsserver plugin runs. The differences are I/O (LSP messages vs tsserver plugin API) and the fact that the LSP doesn't have tsserver's existing language-service to lean on for normal TypeScript work — so the LSP either ships its own TS support (heavy, redundant) or wraps an existing TS LSP (e.g., `typescript-language-server`) and only handles carbon-specific extensions.

Wrapping an existing TS LSP is the right answer per the source material (`carbon-ideas/production/v2/10-standards-and-interop.md§10.3`): "speaks LSP, wraps the Babel DSL pipeline + tsserver via tsserver-protocol bridge." Forwards normal TS questions to the wrapped TS LSP; intercepts carbon-specific ranges and answers itself. Vue's official LSP works similarly.

## Option A: ship the standalone LSP at v1.0

The maximalist option. v1.0 ships with both tsserver-plugin (for VS Code et al.) and a standalone LSP binary (for everything else). Day-one parity across the editor ecosystem.

**What it buys:**
- Helix, Zed, Neovim, Sublime, Emacs users get the same DSL support as VS Code users on day one.
- The "is carbon-native a real framework or a VS-Code-only project?" perception risk is closed off early. Some teams (particularly in Rust-adjacent communities, where Helix and Zed are over-represented) will not adopt a framework that's VS-Code-only.
- The shared diagnostics engine gets a fourth, very different call site early, which forces the architecture to be honest about cross-host portability. Surface bugs get caught.
- **Strategic positioning.** "First-class Helix/Zed/Neovim support" is a marketing line that resonates with the audience most likely to evaluate carbon-native against Tauri. Tauri's tsserver plugin is VS-Code-only as of recent versions; matching them and exceeding them on this front is cheap differentiation.

**What it costs:**
- Roughly 3 weeks of incremental work on top of the tsserver plugin's 6 weeks. That's 9 weeks total for the language-tooling pillar, against a v1.0 timeline that already has too many 9-week commitments.
- The wrapping-an-existing-TS-LSP layer is non-trivial. `typescript-language-server` is a good base but its protocol doesn't expose every internal piece of state; some forwarding logic is awkward. Vue's experience is that this layer takes a quarter to stabilise.
- Distribution: the LSP needs to ship as a separate binary or npm package. `npm install -g @carbon/lsp` is the obvious distribution; cargo install or a precompiled binary in `carbon` itself are alternatives. Decide upfront — late-binding the distribution decision is worse than picking one.
- Editor-specific configuration docs multiply. We need a "set up carbon LSP in Helix" page, a Zed extension, a Neovim `nvim-lspconfig` entry, JetBrains plugin docs, Emacs LSP-mode docs. Each is small, but they're individually small in the way that ten small things become a Wednesday afternoon you didn't plan for.

**Comparable projects:**
- **Vue**: ships both `@vue/typescript-plugin` (tsserver plugin) and `vue-language-server` (LSP). Effectively Option A. Took years of work to stabilise; well-regarded now.
- **Svelte**: similar — `svelte-language-server` (LSP) plus a tsserver plugin. Effectively Option A.
- **Astro**: `@astrojs/language-server` (LSP) plus a tsserver plugin. Similar.
- **rust-analyzer**: pure LSP (no tsserver plugin because Rust isn't TS). VS Code uses rust-analyzer's LSP via an extension. Option A's polar opposite — LSP-only, no tsserver-plugin path.
- **Tauri**: tsserver-plugin only as of recent versions. No standalone LSP. Effectively Option C below.

**Effort:** roughly 9 weeks total (6 tsserver + 3 LSP), per the triage synthesis (CLI-3).

## Option B: ship the standalone LSP at v1.x

The pragmatic option. v1.0 ships with the tsserver plugin only. v1.1 or v1.2 adds the standalone LSP, after the tsserver-plugin has stabilised and the shared diagnostics engine has had a few months of bake time.

**What it buys:**
- v1.0 ships sooner. 6 weeks instead of 9 for the language-tooling pillar.
- The LSP benefits from real usage data on the diagnostics engine. Bugs found in tsserver-plugin's first months get fixed in the engine before the LSP ever ships, so the LSP starts on a more stable base.
- "Helix support coming in v1.1" is a tolerable answer to a Helix user evaluating carbon-native. They'll wait three months. They will not wait three years.
- We get to focus the v1.0 messaging on "VS Code support, the inspector, the testing infra," which is more cohesive than "VS Code + Helix + Zed + Neovim + Sublime + Emacs support, the inspector, the testing infra."

**What it costs:**
- A real population of "I tried carbon-native, found out it had no LSP, switched to Tauri, never came back" users. Hard to size; probably small, possibly larger than expected if Helix/Zed adoption keeps growing.
- The LSP work happens later, when the team has more on its plate (post-v1.0 there's a docs site to maintain, plugin marketplace to grow, real users with real bugs). The 3-week estimate could become 5 if it gets squeezed.
- Some narrow risk that the diagnostics engine evolves in a tsserver-plugin-shaped way during v1.0-to-v1.1, which then needs unwinding when the LSP comes online. Mitigation: design the engine for multiple call sites from day one, even if only one exists.

**Comparable projects:**
- **Most successful frameworks** ship VS-Code-first and add LSP later. The list of frameworks that did this and survived is much longer than the list that launched with LSP day one.
- **Tauri** is in this state right now (no standalone LSP yet); they've taken some heat for it but not catastrophic.

**Effort:** 6 weeks at v1.0 + 3 weeks in v1.x. Same total as Option A, just spread out.

## Option C: never ship a standalone LSP

The minimalist option. The tsserver plugin handles the 90-95% of the market that uses tsserver-loading editors. The other 5-10% don't get first-party support. The community can build something if they want.

**What it buys:**
- Lower total work. 6 weeks for the language-tooling pillar, period. No ongoing LSP maintenance burden.
- One source of truth for editor integration, instead of two. Bug reports are simpler ("which version of which plugin?" instead of "which version of tsserver-plugin AND which version of carbon-lsp AND which editor?").
- The diagnostics engine still exists (it has to, for Babel and CI lint), but its consumers are simpler.

**What it costs:**
- The 5-10% of the market that isn't on tsserver-loading editors is a real population of developers. Many of them are technically inclined and visible in OSS communities. "Carbon-native doesn't support Helix" gets repeated as "carbon-native doesn't support real editor choice" gets repeated as "carbon-native is VS-Code-locked," and the framing snowballs.
- A community-built LSP, if it materialises, is unlikely to share our diagnostics engine. So the failure mode the engine architecture is meant to prevent (multiple implementations of the same rules drifting) happens by social convention rather than by code structure. Worse outcome.
- Cuts off the audience overlap with Rust developers — a core target audience for "I want a Tauri-shape framework with a smaller binary" — who are disproportionately on Helix and Zed and Neovim.

**Comparable projects:**
- **Stripe CLI**, **GitHub CLI**, **Vercel CLI** — none ship LSP, but they're CLI tools, not framework-with-DSL. Different shape.
- **Tauri**: as of recent versions, effectively here. Tauri's situation is uncomfortable but not project-ending.

**Effort:** 6 weeks at v1.0; zero after that. Cheapest by total cost.

## Option D: defer the decision; design for it; ship when needed

The "open the door, walk through it later" option. v1.0 ships only the tsserver plugin, but the diagnostics engine is architected from day one to be a host-agnostic library callable from an LSP front-end if and when one is needed. The LSP front-end itself is a small wrapper that we can build in 2-3 weeks once we decide we need it — or never, if we don't.

**What it buys:**
- Optionality without commitment. We can ship the LSP at any of v1.1, v1.5, v2 without architectural rework.
- The shared-engine architecture is the same architecture Option A or B would force. We get the architectural benefits without the front-end work.
- Decision can be driven by data: if Helix/Zed/Neovim usage of carbon-native users is large enough to justify the work after v1.0 ships, do it. If not, don't.

**What it costs:**
- Same 5-10% of the market is unsupported at v1.0 as Option C. The deferral might never resolve.
- "We'll do it eventually" can become a perpetual deferral; team has to commit to actually doing the work or to officially saying "never."
- A couple of subtle architectural costs that come from preserving optionality (the engine has to expose a slightly more rigid API than tsserver-plugin alone would need; a few abstractions are added that aren't strictly necessary today).

**Comparable projects:**
- **Astro** went from "VS Code only" to "VS Code + LSP" smoothly because they architected for it from the start. Effectively Option D, then promoted to Option B.

**Effort:** 6 weeks at v1.0, plus 2-3 weeks whenever we decide to ship. Total similar to Option A or B if we ship; less if we don't.

## What the source material says

The triage synthesis (CLI-3) prioritises P0 for typegen + tsserver, P1 for the standalone LSP. v0.5 ships typegen + Babel-checked drift. v1.0 ships tsserver + permission-drift in editor. v1.x ships standalone LSP. That's effectively Option B, with explicit phasing.

`carbon-ideas/production/ecosystem/03-language-tooling.md` calls out the standalone LSP as v1.x material: "v1: typegen + tsserver plugin + VS Code extension + permission-drift diagnostic. Later: standalone LSP."

`carbon-ideas/production/v2/10-standards-and-interop.md§10.3` puts the LSP firmly in v2 ("LSP for non-VS-Code editors. Goal: Neovim, JetBrains, Helix, Zed users get the same IDE experience as VS Code users.").

The source material is consistent: tsserver-plugin first, LSP later. Whether "later" is v1.x or v2 is not pinned down.

## What I'd flag if you asked

You said don't pre-decide, so I won't, but for context: my read is that **Option B (ship at v1.x) is the right answer** in most scenarios, with **Option D (architect for it, decide later)** being the safety-net version of B if you want to leave the call genuinely open.

Option A buys you marketing differentiation but at a cost (3 extra weeks during the most cramped period of the project) that the team probably can't afford. Option C is too aggressive a non-commitment — it cedes a real audience for a small saving.

The shared-diagnostics-engine architectural commitment is true regardless of which option you pick. That's the load-bearing piece.

## What revisiting this looks like

Two checkpoints:

**At v1.0 ship**: how loud is the "no LSP" complaint in user feedback? If it's quiet, defer further. If it's persistent and includes specific named users we'd want to keep, accelerate to v1.1.

**At v1.5 / v2 planning**: does the carbon-native user population include enough non-tsserver-editor users to justify the work? Survey the user base; check editor-share telemetry from the docs site (no in-app telemetry, but anonymous docs-site analytics are fine). If yes, ship the LSP; if no, defer indefinitely.

## The question for you

**Do you want a standalone LSP at v1.0 (Option A), at v1.x (Option B), never (Option C), or do you want to architect for it and decide later (Option D)?**

If Option A: I'll write the consequences into `01-cli/command-surface.md` (`carbon lsp` becomes a v1 verb), into `15-documentation-and-onboarding/` (editor-setup pages for Helix, Zed, Neovim, JetBrains, Emacs), and into the v1.0 milestone in this README.

If Option B: I'll add the LSP to v1.x milestones, mark the diagnostics engine as a v1.0 architectural commitment, and leave the per-editor docs as v1.x deliverables.

If Option C: I'll mark this file as resolved with "no first-party LSP, ever." We'd document that publicly so external developers don't ask repeatedly. I'd flag that this option carries the largest "5-10% of market unsupported" cost.

If Option D: same as Option B's architectural commitments, but the v1.x ship is gated on data we collect after v1.0. Option B with an option to back out.

The recommendation in the source material is Option B. The recommendation here is "you decide and tell me." The shared diagnostics engine is mandatory regardless.

## Open sub-questions, downstream of this

Whatever you pick, these need answers next:

1. **What language is the diagnostics engine written in?** Probably TypeScript (path of least resistance from the existing Babel and tsserver-plugin TS code). Could be Rust (if we want to share with Babel-rust replacements like SWC). For v1, TS.
2. **Where does the LSP binary live in the monorepo?** `packages/lsp/` if we ship one. Distribution as `@carbon/lsp` on npm, with `npx @carbon/lsp` as the typical invocation; precompiled binaries via GitHub Releases for users who don't want a Node.js dependency.
3. **Does the LSP wrap an existing TS LSP or implement TS support itself?** Wrap. `typescript-language-server` is the obvious choice. Don't reimplement TS language services.
4. **What's the minimum LSP protocol version we support?** LSP 3.17 is the current spec. Pin it.
5. **Editor-specific extensions/plugins**: do we ship a Zed extension? A Helix language definition? Neovim configs? In what cadence? If Option A or B, yes, at the time the LSP ships. If Option C, no.

These can wait until you've picked the option.

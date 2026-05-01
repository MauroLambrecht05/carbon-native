# 14 — AI & tooling

This is the epic where most frameworks announce too much and ship none of it. AI codegen demos beautifully, the keynote slide writes itself ("describe a settings screen, watch it appear"), and the gravitational pull on a roadmap meeting is enormous. Resisting that pull is what this folder is about.

The question this epic answers is: **how much AI tooling does the carbon-native team build first-party, versus leaving to the ecosystem to build on top of us?** And the default position, going in, is *very little*. The framework's job is to be a great substrate that AI can target — stable DSL, machine-readable manifests, comprehensive types, good docs. The framework team's job is not to ship LLM features.

That distinction is the strategic axis of this whole folder. Everything that follows is a refinement of it.

## Why this is its own epic, despite being "mostly don't"

If the answer were a clean "no AI work at all," this would be a single paragraph in `00-the-frame/what-we-are-not.md` and we'd move on. It isn't, for two reasons.

First, there is genuine first-party work here that *is* AI-relevant, and refusing to acknowledge it would be dishonest. Generating TypeScript declarations from `plugin.toml` so that a developer (and their LLM-powered editor) gets accurate autocomplete on `native fn` calls — that's a thing carbon-native ships. It happens to be enormously valuable for AI-assisted development, because LLMs are dramatically more accurate when they're working against a typed surface. We don't ship it *as* an AI feature — it's a build-pipeline feature whose primary user is `tsserver` — but pretending it isn't AI-adjacent would be silly. That's `codegen-from-manifests.md`.

Second, there is a long list of things the source material proposes shipping first-party that we explicitly do not, and writing down the rationale once means we can point to it later when someone (a contributor, a partner, an investor) asks "but why don't we have this?" Visual editors with bidirectional source sync, AI-driven code scaffolding, "draw from screenshot" features, design-token round-trip with Figma, deterministic session replay for AI training — every one of those is a multi-year company on its own. None of them are carbon-native. Saying so once, with reasoning, is `rejected-ai-features.md`.

So this epic isn't empty. It's a small, deliberate set of files about how the framework relates to the AI wave without being consumed by it.

## The strategic frame

There are three ways a framework can position itself relative to the current generation of AI coding tools (Copilot, Cursor, Codeium, v0, Bolt, Claude Code, the rest):

1. **Build AI tools as a first-party product.** Ship a "carbon AI" subcommand. Train or wire up a model that knows the framework's idioms. Demo the keynote. This is the v0/Vercel approach, and the v0 team has done it well — but v0 is a product company, not a framework team.
2. **Be hostile or neutral to AI.** Treat LLM output as suspect; don't optimize for it; let the ecosystem deal with whatever Cursor produces against your codebase. This is the default for most older OSS projects.
3. **Be a great substrate that AI tooling can target, without building the tooling yourself.** Stable DSL. Machine-readable manifests. Comprehensive types. Good docs. Then let third parties (Cursor plugins, Continue extensions, in-house enterprise tooling, hobbyist VS Code extensions) build the AI experience on top of what you ship.

Carbon-native is taking position 3. The pitch isn't "we have AI" — the pitch is "writing carbon-native is straightforward enough that *any* coding assistant can do it well, because the surface is small, typed, and stable." That's `llm-friendliness-as-strategy.md`.

The bet underneath: the AI tooling layer is going to consolidate on a small number of providers (Cursor, Copilot, Continue, Cody, the in-IDE Anthropic and OpenAI integrations) over the next 2–4 years. We will not out-compete those providers at being an AI provider. We can absolutely out-compete most frameworks at being a *good target* for those providers. So we play the substrate game.

There's a corollary to this bet that's worth stating out loud: **the framework team does not employ ML engineers, does not maintain prompt libraries, does not host inference, does not pay an OpenAI bill on behalf of users.** Every one of those is a different business with different economics from "we ship a desktop application framework." Mixing them produces a company that's bad at both.

## What this epic includes

- **`README.md`** (this file) — the strategic frame.
- **`codegen-from-manifests.md`** — feature brief. The one piece of "AI-relevant" tooling we do ship first-party: `plugin.toml → .d.ts` type generation. It's described in this epic to make the AI angle explicit, but the implementation lives in `05-build-pipeline/type-generation.md`. Here we explain *why* it matters more than it looks.
- **`visual-editor-question.md`** — **CHOICE.** Three positions on visual editing, from "never, third-party scope" through "small first-party JSX-tree inspector" to "full visual editor with bidirectional source sync, CRDT collaboration, and Figma round-trip." The third position is the v4-of-the-long-roadmap dream that would consume the team for years. This file lays out the trade-offs and asks you to pick. It does not pre-decide.
- **`llm-friendliness-as-strategy.md`** — feature brief. The four things we ship that make carbon-native a great LLM target: stable DSL, machine-readable manifests, comprehensive types, good docs. Each is already a deliverable in another epic; this file is about how they compound into a strategic asset. The framework is a substrate, not a SaaS.
- **`rejected-ai-features.md`** — feature brief. The list of AI features explicitly NOT first-party, with one-line reasons each. This is the file we point to when someone asks "but shouldn't we have…?"

## What this epic deliberately does not include

- **An LLM-as-a-service offering.** We do not host inference. We do not have an API key on file. If a user wants to use an LLM with carbon-native, they bring their own provider via whatever editor or CLI tool they prefer. This is consistent with `09-distribution-and-updater/` where we likewise don't host the update server, just specify the format.
- **A "carbon" command that wraps an LLM.** No `carbon ai create`. No `carbon explain`. No `carbon refactor`. The CLI surface in `01-cli/command-surface.md` deliberately has no AI verbs.
- **Prompt templates shipped in the repo.** No `templates/prompts/*.md`. Not because they'd be wrong, but because they'd be a maintenance burden the framework team can't take on, and would compete with whatever the user's editor or coding agent already has.
- **Fine-tuning, training data, model weights, embeddings.** None of this. It's a different industry.
- **A visual editor.** Tentatively. See `visual-editor-question.md` — there's a real argument for a *limited* JSX-tree inspector, and that decision is open. But the maximalist visual editor is not on the table.
- **Anything about how AI-assisted code ought to be reviewed by humans.** That's a generic governance question, not a framework concern. We don't have an opinion to ship.

## How this epic relates to other epics

The cross-references matter, because most of what this epic describes lives elsewhere:

- **`05-build-pipeline/type-generation.md`** is where `plugin.toml → .d.ts` actually lives. This epic just makes the AI angle on it explicit.
- **`06-dsl/`** governs DSL stability — `@needs`, `asset()`, the JSX surface. The narrower we keep the DSL, the better an LLM target it is. The DSL choices made there have AI-strategic consequences whether the framers of those decisions thought about AI or not.
- **`10-devtools-and-testing/`** governs the inspector surface. A "JSX-tree inspector" of the kind discussed in `visual-editor-question.md` option B would live there architecturally, not here, even if its motivation is partly AI-adjacent.
- **`15-documentation-and-onboarding/`** governs the docs. Good docs are the largest single thing that makes a framework LLM-friendly, because every LLM has those docs in its training data or context window. There's an interaction between "writing docs for humans" and "writing docs that LLMs ingest cleanly," and that interaction is the docs epic's problem, not this one.

So this epic is small by design. It's a clear strategic posture, one CHOICE file, two feature briefs documenting what we do and don't do, and a pointer to the type-generation work that the build-pipeline epic owns.

## Status snapshot

Today the framework has:

- A small DSL on top of TypeScript (`@needs`, `asset()`, `using`) that an LLM can learn from a one-page reference.
- Plugin manifests (`plugin.toml`) that are TOML, structurally simple, machine-readable.
- A type-generation step that exists in design but is partially implemented (the `.d.ts` emission for plugin commands isn't shipped yet — `05-build-pipeline/type-generation.md` is the work item).
- No first-party AI tooling, no visual editor, no design-tool integration, and no plans for any.

What's missing:

- The type-generation pipeline finished and shipped (an `01-cli/`-flavored deliverable).
- A clear "this is how you point an LLM at a carbon-native codebase" page in the docs (`15-documentation-and-onboarding/`).
- The decision in `visual-editor-question.md` about whether *any* JSX-tree inspector is in scope.

That's the entirety of the v1 AI-and-tooling story. It's deliberately a small list. The danger of this epic is not that we under-ship — it's that we get talked into over-shipping.

## Reading order

If you have one minute: read this README, decide that "be a substrate, not a SaaS" matches your instincts, and stop.

If you have ten minutes: read this README plus `llm-friendliness-as-strategy.md` and `rejected-ai-features.md`. That's the complete posture.

If you're trying to make the visual-editor call: read `visual-editor-question.md`. It's the only decision in this epic that's open.

If you're auditing what AI-relevant work the framework actually ships: read `codegen-from-manifests.md` plus the cross-link to `05-build-pipeline/type-generation.md`.

## Open sub-questions

These are the items that need answers before this epic is "done":

1. **Does the visual-editor question land at A, B, or C?** This is the only real decision in the epic. `visual-editor-question.md` lays out the trade-offs but does not pre-decide.
2. **Do we publish a "machine-readable framework manifest" — a single JSON/TOML file describing the DSL, the JSX intrinsics, the manifest schemas — that third-party AI tooling can ingest?** Discussed in `llm-friendliness-as-strategy.md`. Cheap to ship, high optionality, but adds an artifact we then have to keep accurate.
3. **Do we explicitly bless one AI-tooling integration (e.g., a Continue extension, or a Cursor `.cursorrules` file shipped in `carbon create` templates) as a "first-party recommended" choice?** This is a docs question disguised as an AI question. Probably belongs in `15-documentation-and-onboarding/` if it happens.
4. **What changes about this posture if the AI-tooling landscape consolidates around an open-protocol standard (something like LSP-for-AI, or an MCP-shaped framework-description format)?** We'd want to be early to support that protocol. But betting on which protocol wins, before there's a winner, is the kind of bet we don't take.

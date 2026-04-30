# LLM-friendliness as strategy

The argument of this file is that carbon-native's posture toward AI tooling is *substrate, not product*. The framework team does not ship LLM-driven features. The framework team ships a substrate that, by virtue of being small, typed, stable, and well-documented, is an excellent target for any LLM-driven feature anyone else cares to build. That's the whole strategy. It is also, in the balance of probability over the next 3–5 years, more valuable than shipping a first-party AI feature would be.

This file is a feature brief in the broad sense — it describes the four substrate-level investments that make the strategy real, why each one matters, and what each one costs. None of these investments is *new* work conceived for AI reasons. All of them are work the framework would be doing anyway, framed here in terms of how they compound.

The framing matters because it's the answer to "what does carbon-native do about AI?" The answer is not "we have an AI feature." The answer is: "we ship a small typed surface, four kinds of metadata, and great docs. Whatever LLM tooling someone wants to point at carbon-native works as well as the LLM allows." That's a more durable claim than any single AI feature would be, because it doesn't depend on which model is current, which IDE is winning, or which prompting technique is fashionable.

## The four substrate investments

These are the four things the framework ships that, taken together, make it an LLM-friendly target. Each lives primarily in another epic; this file is about how they compound.

### 1. Stable DSL with a small surface area

Carbon-native is JSX plus a tiny set of additions: `@needs(...)` for capability declarations, `asset("./...")` for content-addressed bundling, `using` for explicit resource lifecycle, and the JSX intrinsic element types (`<Window>`, `<Button>`, `<Canvas>`, etc.). That's it. That's the entire DSL.

The bet underneath is that **a small DSL is a good LLM target precisely because there are few ways to express any given thing.** General-purpose JavaScript, which has thirty ways to write a for-loop and twenty ways to define a component, is harder for an LLM to be precise about than a domain-narrowed surface where there is one obvious way to do most things. This is the same property that makes Solid easier for an LLM than React (Solid has signals; there's one way to make state reactive). It's the same property that makes Tailwind easier than open-ended CSS. It's the same property that makes Pydantic easier than ad-hoc Python validation.

The cost of preserving this property is real: it means resisting feature additions that would broaden the DSL. Every "let's add `draw {}` blocks for shaders," every "let's add a custom JSX-pragma for animations," every "let's add a magic decorator for memoization" is a step away from the small-surface property. The decision in `06-dsl/` to drop the textual preprocessor and the `draw`/`on`/`native fn`/`worker fn` keyword forms is, among other things, an LLM-strategy decision — narrower DSL, better LLM target, even though the framers of that decision were thinking about contributor-onboarding tax, not AI.

The deliverable: the DSL stays small. We don't grow it without a strong reason. We document the entire DSL on one page. An LLM with that one page in its context window can write correct carbon-native code.

This is a guardrail, not a feature. The work to maintain it is *not adding things*, which is a different kind of work from shipping a thing.

### 2. Machine-readable manifests at every layer

Every artifact in a carbon-native project that has structure has a manifest:

- **`carbon.toml`** — the app manifest. Window properties, plugin declarations, capability grants.
- **`plugin.toml`** — the plugin manifest. Commands, capability requirements, ABI version.
- **`carbon.lock`** — the resolved capability lockfile. Generated; checked into version control; reviewable as a diff.
- **The bundle metadata** — what's in the `.qbc.zst`, what version of the kernel it targets, what plugins it expects.
- **The signed-tar plugin distribution format** — the manifest of what's in the tarball, the per-platform binaries, the signatures.

Each of these is TOML or a small structured format, parseable by any language, validatable against a published schema. None of them is "JSON inside a comment in a `.tsx` file." None of them is "regex this regex out of the source code." Every layer of the framework that has metadata exposes that metadata as a real file with a real schema.

The bet underneath: **LLMs operate well on structured input.** When an LLM is asked "what plugins does this app use?", it is dramatically more accurate when the answer is "read `carbon.toml` and look at the `[plugins]` table" than when the answer is "scan every TypeScript file for `import { something } from "@plugin/xyz"` patterns." The structured approach is also more accurate for humans — code reviewers, static analysis tools, IDE features. AI happens to benefit; it isn't the primary motivation.

The deliverable: every machine-readable artifact has a published JSON schema. The schemas live in a known location. They are versioned. They are stable across minor versions. They are consumable by any tool that wants to validate or generate or transform a carbon-native project's metadata.

The cost: schema discipline. Once a schema is published, it can't change without a versioning event. We ship fewer "experimental" config keys than we'd like to. We commit to ABI-style stability for the metadata layer. This is a real constraint — and it's the same constraint that makes capability codegen work, so the cost is amortized.

### 3. Comprehensive types

This is the big one and the one that carries the most concrete deliverable. The deliverable lives in `05-build-pipeline/type-generation.md` and is described in this epic from the AI angle in `codegen-from-manifests.md`.

The summary: every plugin command produces a typed declaration. Every JSX intrinsic has a typed prop interface. Every framework primitive (signals, effects, stores) is typed. Every capability declaration produces a typed surface. Every config file has a typed schema. The TypeScript types are not optional, not "a nice-to-have," not "we'll get to it" — they are the primary substrate for both tsserver and any LLM-driven tool that touches the code.

The bet underneath: **types are the highest-leverage thing a framework can do for LLM accuracy.** Every coding-assistant of the current generation operates on TypeScript declarations as its primary source of truth about library shapes. The frameworks that ship comprehensive types get accurate LLM output. The frameworks that don't, don't.

The deliverable: see `codegen-from-manifests.md` for the implementation. The strategic point here is that *types are AI infrastructure*, even though they were conceived for `tsserver` and human developers.

### 4. Comprehensive, AI-ingestible documentation

The fourth substrate investment is the docs. This lives in `15-documentation-and-onboarding/`. The AI angle on it is worth making explicit.

LLMs that have been trained on the open web have absorbed every framework's documentation into their weights. The frameworks whose docs are clear, complete, internally consistent, and structured as discrete pages with clear titles get the best results from LLM-assisted development. The frameworks whose docs are sparse, scattered across a wiki and a blog and a Discord, get worse results. This isn't a future hypothesis — it's already the operating reality. Ask Cursor to write a Tauri app and ask it to write a Slint app; the gap in output quality maps directly to the docs gap.

There are two ways to win this:

- **Be ingested into model training data.** This is automatic if the docs are public on the open web. It's slow (lag of months to years between docs publication and the next round of model training).
- **Be ingestible at runtime via context-window inclusion.** This is faster. If the framework publishes a single concatenated `docs.txt` (or, more realistically, a sitemap pointing to all docs pages, plus a `llms.txt` per the emerging convention) that an LLM can fetch and include in its prompt, an in-IDE coding assistant can have the *current* docs even before model retraining.

Both paths matter. The deliverable is: the docs site has a `/llms.txt` (or equivalent) that's a single file containing the entire docs corpus, structured for LLM consumption. The cost is approximately zero — it's a build step that concatenates the existing markdown. The benefit is real: any LLM-driven tool that points at carbon-native gets current accurate docs in its context.

This is `15-documentation-and-onboarding/llms-txt.md` (which doesn't exist yet but should). It's an AI-relevant deliverable that lives in the docs epic, like the type-generation deliverable lives in the build-pipeline epic.

## How these compound

Each of the four investments is individually useful — for humans, for tooling, for accessibility, for portability. The compounding effect is what makes them an AI strategy:

- An LLM is given a carbon-native project. It reads the small typed DSL surface (substrate 1 + 3). It reads the machine-readable manifests (substrate 2). It reads the docs from `llms.txt` (substrate 4). With those four ingredients, it knows what the project is, what it can do, what plugins it has, what capabilities those plugins need, what types are flowing through the code, and what the framework's idioms are.
- Compare to an LLM given an Electron project. It reads JavaScript with a thousand idioms. It guesses about which `node_modules` are first-party Electron and which are arbitrary npm packages. It has no manifest of "what this app can do." Its types are partial. Its docs are scattered across multiple repos.

The carbon-native project is a *better LLM target*, not because we built an AI feature, but because we shipped four substrates that compound.

The strategic claim: **this compounding effect is more valuable, on a 3–5 year horizon, than any specific AI feature would be.** A specific AI feature is tied to a specific model, a specific UI, a specific prompting technique, a specific provider's API. All of those churn rapidly. The substrate doesn't churn — types are types, manifests are manifests, docs are docs. Whatever the AI tooling layer looks like in 2027, the substrate is still useful to it.

## Why the team doesn't ship LLM products

The corollary of the substrate strategy is that the team doesn't ship LLM products. This needs to be stated, not implied, because the gravitational pull on a roadmap meeting toward "let's ship an AI feature" is enormous and the rationale for *not* doing it has to be explicit.

Reasons:

1. **The team's competence is desktop frameworks.** It is not LLM products. We do not employ ML engineers. We do not have prompt-engineering expertise. We do not have evaluation infrastructure. Building an LLM product without those is shipping a worse version of what other teams ship better.
2. **LLM products have ongoing costs the framework's pricing model can't support.** Inference costs money. The framework is open-source and free. Wrapping a paid inference layer around free framework code creates a business-model problem the project isn't structured to solve.
3. **LLM products age fast.** A "carbon AI codegen" feature wired up against GPT-4 in 2024 is a museum piece by 2026. Maintaining it through model churn is a full-time engineering responsibility. Letting Cursor and Copilot do their own model selection means we don't pay that maintenance cost.
4. **The substrate strategy works regardless of which AI tool wins.** If Cursor dominates, third parties build Cursor integrations against carbon-native's substrate. If Copilot dominates, same thing. If something we haven't heard of yet dominates in 2027, same thing. We are not betting on a specific provider — we are betting that providers will exist and will benefit from a good substrate.
5. **It's a different company.** v0, Bolt, Replit, Cursor are companies. Each has raised significant capital. Each has product-management, ML-engineering, and developer-relations functions sized for that product. The framework team is a framework team. Pretending otherwise produces a company that is mediocre at both.

## What "good substrate" looks like in practice

To make the strategy concrete: imagine the user experience of pointing Cursor (or Continue, or Claude Code, or whatever editor-integrated coding assistant) at a carbon-native project.

- The assistant reads the project's `tsconfig.json`. It picks up the typed declarations from `node_modules/.carbon/native.d.ts`. It knows every plugin command's signature.
- It reads `carbon.toml`. It knows what plugins are installed and what capabilities are granted.
- It reads `carbon.lock`. It knows what the resolved capability surface is.
- It is asked to write a feature: "add a settings screen with a clipboard-copy button."
- It generates a `Settings.tsx`. It uses `<Button>` from the JSX intrinsics. It calls `clipboard.write_text` from the typed plugin surface. It knows it needs `@needs(["clipboard.write"])` because the typed surface enforces it.
- The user accepts the suggestion. The build runs. It works.

That is the strategy. The framework team did not build any of the AI feature. The framework team built four substrates. The AI feature was built by a third party (Cursor) and works *because* of the substrates.

This is what "be a great substrate" means. It is unglamorous. It produces no keynote demo. It is also, in the team's actual constraints, the right thing to do.

## What this commits us to

The substrate strategy is not free. To make it real:

- DSL stability is a hard commitment. Breaking changes to the DSL, even minor ones, churn every LLM tool that's been trained on or context-stuffed with the previous version. The DSL evolves through a deprecation cycle measured in major versions, not weeks.
- Manifest schema stability is a hard commitment. Same logic.
- Type generation is a deliverable, not a maybe. `codegen-from-manifests.md` describes it. It has to ship for v1.
- Docs maintenance is a deliverable. The docs site is part of v1. The `llms.txt` is an artifact of v1.
- The team commits to *not* shipping AI features. This is a discipline commitment as much as a technical one. Every "but couldn't we just add a small AI feature?" gets pushed back on by reference to this file.

In return, the project gets a strategic asset that doesn't depend on the team's having ML expertise or running inference, doesn't compete with the products of better-resourced teams, doesn't churn with model releases, and compounds across every AI tool that gets built over the next decade.

## Comparable projects

Looking at how other frameworks have positioned themselves on this axis:

- **Tauri**: substrate-only. Tauri does not ship AI features. They have invested in TypeScript types (`tauri-bindgen`), in the `tauri.conf.json` schema, and in docs. Cursor and Copilot work well against Tauri projects. The Tauri team did not build the AI integration; they built the substrate.
- **Slint**: substrate-only. Slint's authoring language is small and structured; the compiler emits structured artifacts; the docs are good. LLMs do moderately well on Slint code. The Slint team did not build AI features.
- **Flutter**: substrate-mostly. Flutter has invested in `dart fix` and other static-analysis tools that LLMs benefit from. Flutter does not ship a first-party AI codegen tool; FlutterFlow is third-party.
- **React, Vue, Svelte, Solid**: substrate-only. Same pattern. None of these frameworks ships AI features. All of them are well-supported by AI tools.
- **Vercel/Next.js**: hybrid. Next.js the framework is substrate. v0 the AI product is a separate thing built by the same company. The separation is instructive — it lets the framework be a framework and the product be a product.

Carbon-native lives in the same pattern as Tauri, Slint, React, Vue, Svelte, Solid, Flutter. We invest in substrate. We don't ship AI features. If the project ever has the resourcing to do a v0-equivalent, it would be a separate product line, not a feature of the framework.

## Open sub-questions

1. **Do we publish a `/llms.txt` from the docs site?** Cheap to do; small upside; high optionality. Probably yes. Lives in `15-documentation-and-onboarding/`.
2. **Do we publish a "framework description manifest"** — a single JSON file describing the DSL, the JSX intrinsics, the manifest schemas, the capability kinds — that LLM-tooling can ingest as a single artifact? Strong optionality; small ongoing maintenance cost (must be regenerated each release). Probably yes. Belongs in `05-build-pipeline/` or its own file in this epic.
3. **Do we ship a `.cursorrules` template** in `carbon create`? Cheap; helps Cursor users; locks us in to Cursor as a "blessed" tool, which is a marketing decision more than a technical one. Could ship for multiple tools (`.cursorrules`, `.continuerc`, `.aiderrules`) generically. Probably yes if any.
4. **Do we evaluate, in CI, that an LLM can produce correct carbon-native code given the substrate?** This is a "prove the strategy is working" question. It's also testing-against-a-moving-target — which model? which prompts? — which is exactly the problem the substrate strategy was supposed to avoid. Probably no, with the open question of whether a third-party benchmark of this shape would be useful as ecosystem signal.
5. **What happens to this strategy if the next-generation AI tooling moves away from TypeScript declarations as its primary input?** Unknowable. The bet is that types-as-substrate is durable. If the AI tooling layer pivots to "natural language descriptions" or "embedding-based search" as the primary surface, we'd revisit. So far the trend is toward more reliance on types, not less.

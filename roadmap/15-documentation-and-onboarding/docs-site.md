# The docs site

The docs site is the artifact every other thing in this epic produces. Without a running site at a stable URL, there's no tutorial to read, no CLI reference to look up, no "Compared to Tauri" page to cite, no threat model linkable from a security audit, no error code remediation page to land on. The site is the container. This brief covers what's in it, how it's built, how it's kept honest, and how it deploys.

## Stack: Astro + MDX + Starlight (probably)

The docs site is built on **Astro** with **MDX** for content and probably **Starlight** as the theme framework. This is the same stack that Astro's own docs, Solid's docs, Cloudflare's docs, and an increasing share of new project docs run on. The reasons it's the right pick rather than the obvious alternatives:

Astro's content model is *file-system-first*: an MDX page in `src/content/docs/tutorial/01-hello-world.mdx` becomes a route at `/tutorial/01-hello-world` with no routing config. For docs, where the URL structure should mirror the file structure for findability, this is exactly the right ergonomic. Next.js can do this too but with more ceremony; SvelteKit can do it but feels heavier; VitePress (the Vue alternative) is excellent but Vue-flavored in ways that bias the editorial voice.

MDX lets us embed live components in prose. The most important live component is the **runnable code sample**: a JSX snippet that compiles and runs in the playground iframe without leaving the page. Every snippet in the tutorial that says "save this and run it" should also have a "try it now" button that opens the playground pre-loaded. This is what Solid's docs do beautifully and what Vue's docs do extensively. Pure-Markdown sites can't do it. MDX is the floor.

Starlight is Astro's official docs theme. It provides the navigation sidebar, the search, the table-of-contents on the right, the theme switcher, the version dropdown if we use it, and the i18n harness if we ever want it. Adopting Starlight saves about 6–8 weeks of theme-and-layout work over building from scratch with raw Astro. The cost is some opinionatedness in the layout — Starlight wants its sidebar to look a particular way — but those opinions are reasonable for a docs site, which is what the theme is for.

The deploy target is Cloudflare Pages or Netlify, both of which have first-class Astro support and free tiers that comfortably handle a docs site's traffic. CI is GitHub Actions (since the rest of carbon-native is). Source lives in the same monorepo as the framework, in `docs-site/`, so PRs that change runtime behavior can include docs updates in the same diff.

If Astro+MDX+Starlight feels under-debated, that's because the alternatives are all variations of "the same shape, slightly different." Docusaurus is a viable Facebook-flavored alternative; Mintlify is a viable hosted alternative; VuePress is a viable Vue-flavored alternative. None of them buys us anything Astro doesn't, and Astro is the most active and most featureful for our needs.

## Section structure

The site has seven top-level sections. The order matters for new-reader flow.

### Getting Started

The home page and the first thing a developer sees. Three things: a one-paragraph description of what carbon-native is and isn't (mirrored from `00-the-frame/`), a "Get Started" call-to-action that goes to the tutorial's first page, and a small set of "Why carbon-native?" callouts that name the architectural bets honestly.

This section also includes the install page (`carbon-native.dev/install`), which gives the one-line install command per OS plus a manual-install fallback. Tauri's install page is the model — it's a single command, no scrolling required, no account creation, no telemetry consent screen. That bar.

There's a deliberate choice here: the home page does *not* lead with metrics ("under 2 MB binary!" "100 ms cold start!"). Those numbers are real but they sound like marketing. Instead the home page leads with "what this is for" and "what shipping an app looks like." The metrics live one click away, in `Compared to Alternatives`, where they're contextualized against the alternatives that brag about the same numbers.

### Tutorial

The 10-page guided walkthrough. Owned by `tutorial-strategy.md`. The site's job here is to make the tutorial pages browsable and re-enterable: each page has prev/next links, a progress indicator, a "what you'll have built by the end of this page" callout at the top, and links into the relevant reference docs from any technical term that appears in passing.

A subtle but load-bearing choice: the tutorial is *one path*, not a branching choose-your-own-adventure. It lands on a notarized signed installer specifically for whichever OS the developer is on. We detect the OS in the browser (with a manual override) and show the relevant signing/notarization page. The same tutorial up to page eight; pages nine and ten branch by OS; page ten lands the developer on a `.dmg` (macOS) or `.msi` (Windows) or `.deb`/`.AppImage` (Linux) regardless. The tutorial does not pretend "Windows users can skim the macOS section, you'll get the gist." Skim-reading a notarization tutorial is the source of three days of debugging.

### Concepts

Short, theory-first deep-dives on the load-bearing concepts: signals and reactivity, the scene graph, the plugin model, the capability system, the dev loop. Each is a single page, 1500–2500 words, with diagrams where useful. The Concepts pages are *not* tutorials — they don't say "do this, then do that" — they explain why something is the way it is. Vue's "In Depth" sections are the model.

These pages exist for two reasons. First, the tutorial mentions concepts in passing and a developer who wants to understand "wait, what's a signal?" should have a one-click path to a focused explanation, not a wall of API reference. Second, the Concepts pages are what someone evaluating carbon-native against another framework reads when they want to understand the architecture without committing to building anything yet. They should be readable end-to-end as a 30-minute "what is this thing?" tour.

### CLI Reference

Auto-generated from clap (or whichever argument-parsing layer the CLI ends up with — see `01-cli/language-choice.md`). One page per top-level command, with subcommands and flags exhaustively listed, plus a short prose example for each. The auto-generation runs in CI on every commit; the auto-generated MDX is committed to the repo so a doc reader can browse on GitHub or in their editor without running the build.

The hand-edited additions to the auto-generated reference are: the prose examples (one to three per command), the cross-references ("see also: `dev-loop.md` for the dev mode in depth"), and the troubleshooting callouts where common errors are described inline. Auto-generation handles the structural skeleton; humans add the warmth.

This is the same shape Cargo's docs use. Clap-derived help → expanded prose → cross-references. It works because the structural surface (the flags, the args, the subcommands) is mechanical and the human-flavored parts are clearly distinguished.

### Plugin Author Guide

The narrative tutorial for someone who wants to write a plugin. Distinct from the Plugin System reference (which lives partly here, partly in `03-plugin-system/`). The author guide is prose-heavy, with a worked example: building a small plugin (probably a notifications plugin or a clipboard plugin — small enough to fit in a few pages, real enough that the author finishes with a plugin they can ship).

It includes the ABI compatibility matrix (sourced from `03-plugin-system/versioning-policy.md`), the capability declaration syntax, the build process, the signing process, and the publishing process. It's about 25–35 pages of MDX in total — the longest single section after the main tutorial.

The intended audience is a Rust or Zig developer who has shipped some Cargo crate before but has never written a desktop-framework plugin. Where the main tutorial assumes "you're a JS developer," this section assumes "you're a systems developer." The tone shifts accordingly: more terse, more API-shaped, fewer "you'll see" friendly notes.

### Compared to Alternatives

This is the page that distinguishes carbon-native's docs from typical framework docs, and it's the one I want to put the strongest opinion behind. It contains four subsections: Compared to Tauri, Compared to Electron, Compared to Flutter, Compared to native (Slint, Iced, egui).

Each subsection follows the same shape. First, what the alternative does well — written in a tone that respects the alternative and acknowledges its strengths. Tauri's WebView2 model means Tauri inherits decades of HTML/CSS work for free; that's a real advantage and we say so. Second, what carbon-native does differently and why — not "better," differently, with the trade-offs named. Third, "you should pick X if..." with at least two scenarios where the *other* framework is the right answer. Vue's framework comparison page does this beautifully and it has earned them enormous credibility; Solid's does the same.

The sentences I want on the Compared to Tauri page, almost verbatim:

> Tauri uses the OS-provided webview to render its UI. This means a Tauri "Hello World" with the same set of UI features will be smaller than ours, the CSS will rasterize using engine-tested production code, and any web library you've used before will work. We chose not to do this. Our reason is that bundling no webview lets us produce pixel-identical output across operating systems, render headlessly for tests, and avoid the long tail of "this works on Windows but not Linux because WebKitGTK." If those properties don't matter to you, **Tauri is probably the better tool for your project.**

That's the tone. Precise, honest, doesn't hedge, doesn't try to win. The reader who needs Tauri leaves and uses Tauri; they're better off and they remember carbon-native's docs as the place that pointed them at the right tool. The reader who is the right audience for carbon-native finishes the page convinced that we know what we're doing.

This kind of writing is uncomfortable to ship because it feels like leaving leads on the table. It's the opposite. Frameworks that pretend to be everything for everyone get adopted by no one in particular and abandoned. Frameworks that name their audience get the right audience and keep them.

### Threat Model

Lives at `carbon-native.dev/security/threat-model`. Sourced from `04-security-and-capabilities/threat-model.md`. The page on the docs site is the rendered version of that document, with cross-links into the capability system reference and the plugin sandboxing tier docs. It's linked prominently from the home page footer ("Security") and from the Plugin Author Guide.

This page exists primarily for two audiences: a security reviewer at an enterprise considering carbon-native, and a security researcher poking at the framework looking for issues. Both want a clear statement of what we defend against, what we don't defend against, what the trust assumptions are, and what mechanisms enforce them. We are not vague. We do not list "best efforts." We say: "the threat model for v1 assumes the developer is trusted and that signed plugins from the developer or vetted third parties are trusted; we do not assume JS app code is malicious; we do not run untrusted code in a sandbox." That sentence answers more reviewer questions than three pages of marketing security copy.

### Migration Guides

A small section that grows over time. v1.0 ships with one migration guide: "Coming from Tauri." v1.x adds the migration tool reference (when `carbon migrate from-tauri` ships per `migrate-from-tauri.md`). v2 may add Electron and Flutter guides if the audience materializes. The Electron one in particular is interesting territory because the audience is huge but the migration is genuinely hard (we don't ship a webview, so the UI has to be ported, not adapted). v1 doesn't promise an Electron migration story; we'd rather not promise than promise badly.

## Auto-generation: what is generated and how

Three things are auto-generated:

The **CLI Reference** is generated from the CLI's arg-parsing layer (clap if Rust, commander/yargs if TypeScript). The generation script runs `carbon --help-json` (which we'd add as a hidden flag) and produces MDX files in `docs-site/src/content/docs/cli/`. The auto-generated files have a header comment that says "Do not edit; regenerate with `pnpm docs:gen-cli`." The hand-edited prose lives in adjacent `.intro.mdx` files that get composed into the final page during build.

The **plugin manifest schema** docs are generated from the `plugin.toml` schema file (a JSON Schema or similar). Each field gets a generated entry; descriptions come from the schema's `description` keys. This keeps the manifest reference in sync with the schema validator without duplication.

The **runtime API reference** is generated from typedoc on the runtime's TypeScript files. This is the most fragile of the three because typedoc has its own opinionated output and integrating it into Astro's content model takes work. There's a typedoc-to-MDX bridge (`typedoc-plugin-markdown`) that's adequate but not great. v1.0 probably accepts the rough edges; v1.1 or v2 invests in a custom bridge if the typedoc output proves too noisy.

What is *not* auto-generated: the tutorial, the concepts pages, the Compared to pages, the threat model, the migration guides, the plugin author guide. Those are all hand-written prose. Auto-generated docs are reference material; humans write narrative.

## Keeping the site honest: the test harness

Docs rot. Code samples become stale, links break, screenshots become inaccurate. The defenses against this are mechanical and live in CI:

**Every code sample in the docs runs in CI.** This is the strictest and most important rule. Each MDX page can include code samples in tagged blocks; the harness extracts them, runs them through the relevant tooling (the JSX samples through the dev-mode build pipeline; the bash samples through a sandboxed shell; the TOML samples through the schema validator), and fails the build if any sample produces an error. This is the same shape Solid's docs use and it's the difference between docs that are correct on day one and docs that are still correct in year three.

**Every internal link is checked.** Astro's build pipeline can be configured to fail on broken internal links. We turn that on. External links are checked weekly by a scheduled job; failures open a GitHub issue rather than failing CI (because external sites go down for non-doc reasons).

**Every CLI snippet matches the current CLI surface.** This is a stricter version of "code samples run." The CLI auto-generation runs first; if a doc page references a flag or command that doesn't exist in the auto-generated reference, the build fails. This catches the "we removed `--legacy-flag` two versions ago and the docs still mention it" failure mode that every docs site eventually suffers.

**Screenshots have a refresh job.** Where the docs include screenshots — the inspector UI, the playground, the installer wizard — a scheduled job re-runs the screenshot capture and visually diffs the result. Failures don't block CI but do open issues, so a UI redesign that invalidates a docs screenshot is at least visible.

This harness is real engineering work — about 2–3 weeks of one engineer's time to set up properly — and it pays back the investment within the first six months by preventing the slow rot every framework's docs eventually suffer.

## Search

Starlight ships with a default Pagefind-based search that's adequate. v1.0 uses it. v1.1 might switch to Algolia DocSearch (which is free for open-source projects and substantially better at typo tolerance, synonyms, and cross-page result ranking) if the default search starts feeling weak. v2 might integrate an LLM-powered "ask the docs" experience but only if we can do it without the failure modes that make those experiences embarrassing. For now: keep search boring and reliable.

## Versioning

v1.0 ships single-version. The site's URL structure does not include a version segment; `carbon-native.dev/tutorial/01-hello-world` is the v1 tutorial, full stop. This is the same shape Tailwind, Solid, and most modern docs use for their initial release.

When v2 lands, we add versioned URLs: `carbon-native.dev/v2/tutorial/...` and the unversioned URLs continue pointing at v1 with a "newer version available" banner. v3 retires v1 (removes from search but keeps URLs alive for archival). This is Vue's pattern and it works well.

There's a temptation to version every minor release. Don't. v1.0 → v1.1 docs are an `Updated for 1.1` callout on affected pages; the URL doesn't change. Versioned URLs are for breaking changes only.

## Editorial process

Docs are reviewed like code. PRs that change the framework include docs updates in the same PR; a "documentarian" reviewer signs off on the docs portion. There's a per-release sweep where an assigned engineer re-runs the entire tutorial cold (on a fresh machine, fresh OS install if possible) and files PRs for anything that broke. This is the only way to catch the bit-rot that the test harness can't see — the "this paragraph is now confusing because we changed the surrounding behavior."

The tone guide is not a separate document; it's enforced by the documentarian's taste. If we ever scale beyond one documentarian, a written tone guide becomes necessary; until then, consistency comes from the reviewer.

## What this brief commits to for v1.0

The site is live at `carbon-native.dev`. Astro + MDX + Starlight, deployed on Cloudflare Pages. The seven sections are present: Getting Started, Tutorial, Concepts, CLI Reference, Plugin Author Guide, Compared to Alternatives, Security/Threat Model. All code samples in the tutorial run in CI. Internal links don't break. Search works. Three external developers have completed the tutorial cold and produced a signed installer. The CLI auto-generation is wired and accurate. The Compared to Tauri page exists and is honest.

What's deferred to v1.1+: versioned docs, Algolia search, the runtime API reference (typedoc) polish, Migration guides for Electron and Flutter, multi-language docs.

## Open sub-questions

1. **Astro vs Docusaurus vs VitePress for the framework choice.** Reasonably settled in favor of Astro+Starlight per the reasoning above, but the call is yours. If you have an opinion on this — perhaps a strong preference for VitePress because the Vue ecosystem feels right — tell me and I'll re-shape the brief.
2. **Do code samples actually live in `.mdx` files or in separate `.tsx` files imported into MDX?** The tradeoff: inline samples are easier to read in the source; separated samples are testable as ordinary code without harness magic. Probably separated for v1, but worth deciding.
3. **What happens to the existing `docs/` folder in the monorepo?** It either dies (everything migrates to the docs site) or stays as developer-internal docs (not user-facing). I'd recommend dies; orphan docs are worse than no docs.
4. **Do we ship a print-ready PDF of the tutorial?** Some developers like to print-then-read. Astro can generate this. Cost is small. Probably yes for v1.0 polish but not blocking.
5. **What's the deploy preview policy?** Every PR gets a preview URL? Only PRs against main? This is a Cloudflare Pages config question with security implications (preview URLs are unauthenticated and indexable by default). Tauri ships preview URLs gated behind the PR's status; we should probably do the same.

These can wait. The shape above is the v1.0 commitment.

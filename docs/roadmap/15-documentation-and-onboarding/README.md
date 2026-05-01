# 15 — Documentation and onboarding

Without docs, every other thing in this roadmap is invisible. The 1.7 MB kernel doesn't matter if no one knows how to scaffold a project. The capability codegen doesn't matter if no one understands what `@needs` does. The hot reload under 250 ms doesn't matter if no one ever gets to a working `carbon dev`. Docs are not a polish item; they are the surface through which every other piece of work becomes adoptable.

This epic owns that surface. The site, the tutorial, the templates, the migration paths, the playground. Everything a developer hits between hearing the word "carbon-native" and shipping their first signed installer.

## The single target

Everything in this epic exists in service of one number: **two hours**. A developer who has never seen carbon-native before, sitting at a clean machine with the OS prerequisites installed, should be able to go from `carbon create my-app` to a notarized signed installer for their platform — `.dmg` on macOS, `.msi` or `.exe` on Windows, `.deb` or `.AppImage` on Linux — in under two hours of wall-clock time, including reading.

Two hours is not arbitrary. It's the length of a focused evening session. It's short enough that someone evaluating a framework on a Sunday afternoon can finish before they lose interest, and long enough that real material can be covered. Tauri's tutorial gets you to a running window in maybe thirty minutes; their notarization story is fragmented across five pages and easily eats another two days. Electron's "Hello World" is fine but their distribution story has been a Stack Overflow expedition for a decade. SolidStart's tutorial is a delight but stops at "your app runs locally," which for a desktop framework is half the story. The two-hour target is the bar where carbon-native's onboarding is *unambiguously* better than the competition.

The target also isn't "a working `carbon dev`." Anyone can ship a tutorial that ends with `npm run dev`. The interesting work — code signing, notarization, installer formats, updater integration — is precisely what every other framework punts on. If we ship a tutorial that goes all the way through and feels smooth, we own that ground.

## Where carbon-native is today

It is impossible. There is no docs site. There is no Astro project. There is no MDX. There is no tutorial. There is a `docs/` folder in the monorepo with seven or eight scattered markdown files of varying age, written for different audiences, none of them publicly hosted. The README in the root is decent at explaining the architecture but it is not a tutorial. The CLI's `--help` output is auto-generated from clap and is correct but charmless.

If a developer today hears about carbon-native and wants to try it, they end up reading the source. That's not adoption; that's anthropology.

The good news is that the absence is total. We don't have a half-built docs site that needs salvaging. We don't have stale tutorials embarrassing us in search results. We don't have a community of users with bookmarks to break. The first version of the docs site is a greenfield project, which means we can pick the right tools and the right shape from day one.

## What this epic covers

Everything that a developer reads, watches, or copies on their way to shipping. Specifically:

The **docs site itself** — the public website hosted at the project's domain that contains every other thing. Built on Astro + MDX, because that is what every modern framework's docs are built on and the surface area is well understood. The `docs-site.md` brief covers structure (Getting Started, Tutorial, CLI Reference, Plugin Author Guide, "Compared to Tauri", Threat Model, Migration Guides), what is auto-generated vs hand-written, what tooling we use to keep it from rotting, and how it deploys.

The **tutorial** — the 10-page narrative walkthrough that takes a real developer from zero to a notarized signed installer. The `tutorial-strategy.md` brief covers the page-by-page shape, what each page lands as a single load-bearing concept, what the final app actually does (a small clipboard history viewer, real but bounded), and what the test harness looks like for keeping the tutorial green across releases. This is the document a successful adoption looks like: someone opens it, types along, and ships an app.

The **templates** — the three projects that `carbon create` scaffolds. The `templates-strategy.md` brief covers the strategic shape of templates (what they teach, what they leave to the tutorial, what they don't include and why), with cross-references to `01-cli/command-surface.md` for the CLI mechanics and `11-stdlib/templates.md` for the stdlib pieces those templates pull in. This is the *strategy* file; the other two own the mechanics.

The **migration story from Tauri** — the v1.x command `carbon migrate from-tauri` that does best-effort port of a Tauri 2 project's config, capabilities, and plugins into carbon-native shape. The `migrate-from-tauri.md` brief explains why this is a PR-magnet feature, what it can and can't translate, where the impedance mismatches are honest about, and why it ships in v1.x rather than v1.0.

The **playground** — the in-browser sandbox where someone can tinker with carbon-native without installing anything. The `playground.md` brief covers the v1 shape (basic Char + Skia-WASM smoke test, no plugins), the v2 ambitions (scene-graph live editor, REPL-as-IDE), and what is explicitly deferred. Cross-references `13-web-migration/` because a render-only WASM target is the same dependency the playground needs.

## What this epic does not cover

A few related things that live in other epics:

The **CLI's `--help` output and error messages** are part of the CLI's command surface, not part of docs. The `Cnnnn` error code system in `01-cli/error-ux.md` integrates with the docs site in that errors link to `https://carbon-native.dev/errors/Cnnnn` remediation pages, but the codes themselves and the prose of the messages are CLI epic territory.

The **API reference for the runtime and stdlib** is partly auto-generated from typedoc and the plugin manifest schemas. The generation infrastructure lives in `10-devtools-and-testing/` (because it's part of the same TypeScript-server tooling); the *publishing* of those references onto the docs site is here. Same content, two epics share the work.

The **threat model document** itself lives in `04-security-and-capabilities/threat-model.md`. The docs site's security section *links* to it. The doc is the responsibility of the security epic; surfacing it well is the responsibility of this one.

The **plugin author guide** is partly architectural (the ABI compatibility matrix lives in `03-plugin-system/versioning-policy.md`) and partly narrative ("how do I write a plugin in Rust?"). The architectural parts are owned by the plugin epic; the prose tutorial of writing a plugin lives here.

This split is the same shape as Vue's docs split between core docs (handled by the framework team) and ecosystem docs (handled by the relevant team that maintains the ecosystem piece). It works as long as the docs site is consistent in tone, navigation, and tooling — which is this epic's job.

## What kind of docs we're building

A strong opinion: carbon-native's docs should be **honest about its weaknesses**. Tauri has WebView2 on Windows, which means their UI inherits decades of HTML/CSS/JS feature work; we don't, and our forms will be uglier in v1. Electron has Node.js APIs available in the renderer, so any npm package that doesn't hit native code "just works"; we don't, and a developer who wanted to use a `pdf.js` for PDF rendering has more friction. Tauri's plugin ecosystem is older and has more third-party plugins; ours starts at zero. Flutter has hot reload that is genuinely magical and ten years of polish; ours is good but not equivalent on day one.

These are the kinds of comparisons that, if we omit them, get found and amplified by people on Hacker News three weeks after launch. If we name them up front, we get the credit for being honest *and* we frame the conversation. Vue's docs are the gold standard at this — they have a "Comparison with Other Frameworks" page that names React's strengths first and then explains where Vue diverges and why. Astro does the same. Solid does the same. Carbon-native's "Compared to Tauri" page should read as if it was written by a Tauri user who picked carbon-native deliberately, not by a salesperson.

The flip side is that the docs should also be **opinionated about what carbon-native is for**. A developer who wants to ship a web app in a window should be told, on the home page, "use Tauri, it's better at that." A developer who wants a small, fast, native-feeling tool with a web-flavored authoring story is the right reader. The docs should help the wrong reader find the right framework, fast, instead of starting them down a tutorial that will leave them frustrated. Filtering at the door is a kindness.

## How the pieces compose

The narrative shape, top to bottom, is:

A developer lands on `carbon-native.dev`. The home page tells them in a paragraph what carbon-native is, what it is not, and who it's for. There's a "Get Started" button leading to the Tutorial.

The Tutorial is the on-ramp. By page three, they have a window on screen with their name in it. By page seven, they have plugin integration working. By page ten, they have a signed `.dmg` (if on macOS) or signed `.msi` (if on Windows). The tutorial uses one of the v1 templates — `with-plugin` — as the starting point, so the developer is touching real production-shape code throughout, not toy code that gets rewritten in the next chapter.

After the tutorial, they're either convinced and want to build their own app — at which point the templates and the CLI Reference take over — or they're curious about how carbon-native compares to alternatives, at which point "Compared to Tauri" and the threat model are the next reads.

If they get stuck mid-tutorial, every error has a link to a remediation page. Every CLI command has its own page in the auto-generated reference. Every concept (signals, capabilities, plugins) has a one-page deep-dive linked from where it first appears.

If they want to migrate an existing Tauri project, `carbon migrate from-tauri` is the v1.x answer. The migration page acknowledges what won't translate cleanly (HTML/CSS UI is the obvious one — they'll have to rewrite that into JSX) and tells them honestly: "this saves you a few days of config wrangling but you still own a UI port."

If they want to play before installing anything, the playground is one click away. They get a JSX editor, a live preview, and the satisfaction of seeing carbon-native work without `cargo` or `bun` on their machine. The playground deliberately does not pretend to be a full IDE — that's a v2 ambition — but it does enough to give a feel.

## Status snapshot

Not started. There is a `docs/` folder with old README-shaped material; everything in this epic is greenfield from there.

The estimated scope of work, summed across the five briefs:

- Docs site infrastructure (Astro setup, MDX, deploy, link-checking, code-sample test harness): about 3–4 weeks.
- Tutorial: about 4–6 weeks for a polished 10-page version with a working sample app and a CI gate that runs every code sample on every release.
- Templates: about 2–3 weeks for the three v1 templates plus the harness that keeps them building.
- Migration tool (`carbon migrate from-tauri`): about 4–6 weeks, but slips to v1.x.
- Playground: about 4–6 weeks, depends on `13-web-migration/` shipping a render-only WASM target.

That's 17–25 person-weeks of work for the v1.0 surface (everything except `migrate from-tauri` and the playground), plus another 8–12 weeks for v1.x. Realistic timeline with one full-time documentarian and intermittent help from engineers: about three months for v1, another two for v1.x. Compresses if more people pitch in but fights against itself if too many cooks are in the kitchen — docs prose is one of the things that benefits from a single voice.

## Reading order

If you've never thought about this epic before, read in this order: `README.md` (this file) → `docs-site.md` → `tutorial-strategy.md` → `templates-strategy.md` → `playground.md` → `migrate-from-tauri.md`. The site is the container, the tutorial is the centerpiece, the templates feed both, the playground is the lower-friction alternative entry point, and the migration tool is a lateral path for an audience that already has a project.

If you're trying to make a v1.0 commit-or-defer call, focus on `docs-site.md` and `tutorial-strategy.md` and `templates-strategy.md`. Those three are non-negotiable. The other two are real but slippable to v1.x.

If you're trying to evaluate the marketing surface (what gets us press, what gets us Hacker News engagement), `migrate-from-tauri.md` is the PR magnet. A clean Tauri-to-carbon migration story is the kind of thing that gets shared.

## What v1.0 success looks like

The docs site is hosted at a stable URL. The tutorial lands a third-party developer on a notarized signed installer in under two hours, verified by at least three external developers running through it cold. The three templates work: `carbon create my-app` produces a project that runs, builds, and bundles without manual intervention. The CLI Reference is auto-generated and accurate. The "Compared to Tauri" page is honest enough that a Tauri developer reading it nods. The threat model is linked and readable. The plugin author guide gets one external person to ship one external plugin.

That's v1.0 done.

v1.x adds the migration tool, the playground, and whatever cleanup the v1 launch shakes out. v2 adds the scene-graph live editor, the REPL-as-IDE, the multi-language docs (Japanese, Mandarin, German being the reasonable first three for a developer-tools audience), and whatever the actual users have been asking for that we couldn't predict.

## Open sub-questions

These can wait until you've read the briefs, but you should know they're open:

1. **Who owns the docs role?** A dedicated documentarian, a rotating engineering responsibility, or a hybrid? The Vue docs are written by a small dedicated team; the Solid docs are mostly community-maintained; Astro's are professional-grade and clearly resourced. Carbon-native's quality bar is closer to Astro's than Solid's, which implies dedicated ownership. But the framework team is small. This is a hiring decision wrapped in a docs decision.
2. **Do we ship docs in any language other than English at v1.0?** Probably no. v1.x maybe Japanese (large desktop-tools audience). v2 broader. But this needs to be answered before the docs site infrastructure makes assumptions that lock us in.
3. **How much of the docs site is the same codebase as the playground?** They could share Astro infrastructure, or the playground could be a separate Vite app. Trade-offs in `playground.md`.
4. **Versioning of docs?** Does `carbon-native.dev/v1.0/tutorial` exist alongside `carbon-native.dev/v1.1/tutorial`? Astro Starlight supports this. Cost is real (every page version multiplies). v1.0 ships single-version; v1.x adds versioned docs once we've shipped enough that older versions matter.
5. **What's the editorial tone?** Vue's docs are warm and slightly playful. Astro's are professional and crisp. Solid's are dense and engineer-flavored. Carbon-native's tone should probably be: precise, opinionated, honest about tradeoffs, no marketing speak. Closer to Solid than Vue. This is a style guide question that gets answered once the first chapter of the tutorial is written and someone reads it back.

These can all wait. The shape above is the v1.0 commitment.

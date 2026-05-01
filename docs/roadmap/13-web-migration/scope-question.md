# Choice: do we ship a web target, and if so, in what shape?

This is the load-bearing decision in the web-migration epic, and the only one that has to be answered before the rest of the folder becomes actionable. The other three files (`canvaskit-tradeoffs.md`, `playground-vs-production.md`, `if-we-ship-it.md`) exist to make this decision well-informed; they do not, on their own, settle anything.

The default position, per `00-the-frame/what-we-are-not.md`, is that carbon-native is desktop-only and that web is "pending decision, not committed." This file lays out the three real options for unsticking that pending decision. **It does not pre-decide.** When you've chosen, tell me which option, and I'll write the consequences across the rest of this folder, into `02-binary-size-and-cold-start/` (where the WASM binary is its own budget), into `07-renderer/` (where the abstraction discipline matters more or less depending on the call), and into `15-documentation-and-onboarding/` (where the playground story changes shape).

## What "shipping a web target" actually means

Before evaluating positions, get specific about the shape, because "web target" is overloaded.

A carbon-native web target, in the form proposed by `production/v2/09-web-target.md` and `production/long-roadmap/03-v3.md`, would look like this:

- The same Solid + JSX source tree compiles to a different output bundle when invoked with `carbon build --target web`.
- The renderer is `tiny-skia` cross-compiled to `wasm32-unknown-unknown`, painting into a `<canvas>` 2D surface — or, alternatively, `canvaskit-wasm` (Google's official Skia-in-WASM build), which is larger but more battle-tested. The choice between them is in `canvaskit-tradeoffs.md`.
- The JS engine is QuickJS, also compiled to WASM. The same bytecode-loading path the desktop runtime uses works in the browser, modulo the fact that V8 in the host browser is sitting right there and could theoretically run the JS faster — but at the cost of needing a second compilation target.
- `native fn` calls fail. Either at build time (the build flag `web.allowPlugin = "error"` rejects any unguarded `native fn` resolution) or at runtime (the `web.allowPlugin = "stub"` flag inserts a thrown error). The default is build-time rejection; the stub mode is for testing.
- `@needs(...)` capability annotations are stripped or ignored at runtime; the build pipeline uses them to validate that no unreachable native paths slipped through.
- `worker fn` declarations map to web workers, which is a clean enough mapping that it mostly "just works."
- `asset()` declarations resolve to URLs instead of bundle-internal handles.
- The output is a static bundle: `index.html` + `app.wasm` (the carbon-native runtime) + `app.js` (the bundled Solid app code) + assets folder. Servable from any static host.

That is the technical shape. The product question is which use cases that shape is actually meant to serve, and that's where the three positions diverge.

## Position A: skip — never ship a web target

Carbon-native is and remains desktop-only. The web is a different framework's problem (Solid/Vue/Svelte for general-purpose; Tauri or Electron if a single team really needs both). The docs playground is built using one of those existing frameworks, with the carbon-native examples either pre-rendered as videos/screenshots or simulated by a hand-written mock. The "embed anywhere" use case is not addressed.

**What it buys:**

- **Focus.** Every engineer-week not spent on a web target is a week spent on the things that are actually load-bearing for v1: getting the kernel to 1.5 MB, shipping the plugin ABI, building capability codegen, getting HMR under 250 ms. The opportunity cost of a web target is real and measurable.
- **No long-tail maintenance.** A shipped web target is a permanent commitment. Browser APIs drift. CanvasKit gets security advisories. The WASM binary needs revalidation across Chrome/Firefox/Safari versions. None of that exists if we don't ship.
- **No marketing dilution.** "Carbon-native is a desktop framework" is a clean message. "Carbon-native is a desktop framework, with a web target that doesn't really do most of what you'd want in a web framework" is a confusing one. The clean message converts adopters faster.
- **No risk of the wrong people adopting it.** The danger of shipping a web target is that someone uses it for the wrong thing — tries to build a real production web app on it, hits the limitations, blames the framework, writes the angry blog post. If the target doesn't exist, that failure mode doesn't exist.
- **Smallest surface area for security review.** A WASM build that runs in a browser is a different threat model than a native binary. The browser sandbox is ours-by-default for free, but the path from "user opens the page" to "JS bytecode interprets adversarial-looking input" is a real attack surface that needs review. Skipping the target skips the review.

**What it costs:**

- **No real docs playground.** This is the biggest cost, and it's not small. Frameworks without playgrounds adopt at a fraction of the rate of frameworks with playgrounds. The mock/simulation approach is workable for some examples (a static screenshot of a button suffices) but breaks down on anything dynamic — animations, list virtualisation, drag-and-drop, anything where "see the example, edit it, see it change" is the demo. A docs site without those is markedly worse than a docs site with them.
- **No embed story for production.** If a customer ever asks "can I embed a carbon-native dashboard in our partner portal," the answer is permanently "no." That door closes. Reopening it later is much more expensive than keeping it open from the start, because the renderer abstraction would need to be re-clean-roomed.
- **The keep-doors-open discipline lapses.** If we publicly commit to "no web target ever," the team and contributors will start making decisions that violate the discipline — direct dependencies on `softbuffer`-shaped pixel surfaces, hard-coded plugin loading paths, etc. The cost of a future about-face becomes much higher.
- **Loss of a marketing axis.** "Try carbon-native in your browser, no install required" is a nontrivial conversion lever that every other modern UI framework has access to. Skipping the web target means the lever is unavailable.

**What comparable projects do at this position:**

- **Slint** (the closest comparable, similar size budget, same desktop-first orientation): no web target. Slint focuses on embedded and desktop. Their docs playground simulates examples in a contrived way; they have not bled adoption visibly from this, but Slint's audience is also smaller and more specialised than carbon-native is targeting.
- **Iced** (Rust UI framework): no production web target, despite occasional experimental branches. Their adoption pattern is "Rust developers who want pure-Rust UI" — a narrow audience for whom a web playground matters less.
- **Druid** (now archived) and **egui** (immediate-mode Rust): egui has a web demo via wasm-bindgen + CanvasKit-style rendering, and it works tolerably for tiny widgets. The egui web demo exists primarily as a marketing surface, not a production target. The team explicitly tells users not to ship egui-on-web for real applications.

**What this position implies for v1 and beyond:**

- The renderer abstraction discipline relaxes. We can take direct dependencies on `softbuffer`, on `tao`-specific surface handling, on plugin loading paths that assume a filesystem.
- The plugin ABI does not need a `web_behaviour` field. Plugin authors do not need to think about web at all.
- The CLI verb surface in `01-cli/command-surface.md` does not include `--target web`.
- The docs playground in `15-documentation-and-onboarding/` becomes a "static + screenshot + downloadable starter" exercise. Acceptable; not great.
- The "embed anywhere" market is conceded permanently to Electron/Tauri/web-native frameworks.

**Effort to enact this position:** zero. It's the default. We just stop entertaining proposals.

## Position B: playground-only — ship a web target used internally for the docs site, not marketed for production apps

The web target exists, but its scope is explicitly bounded: it powers the carbon-native docs site's playground and the embedded marketing demos on the project's homepage. It is not documented as a thing third-party developers can deploy. It is not on the CLI's public verb surface, or it's there with a `--experimental` flag and a warning. The build tooling that produces the web bundle is internal-use-tier — it works, but it isn't a supported product surface.

This is the "we need a playground; we don't need a market" framing. We ship the technical shape because we need it for ourselves, not because we're selling it.

**What it buys:**

- **A real playground.** Live, editable code examples in the docs. The reactivity actually runs. Animations actually animate. Tables actually scroll. The conversion-rate-improving thing that Solid, Astro, Svelte, Vue all have, carbon-native has too.
- **Embedded marketing demos.** Homepage hero with a real interactive carbon-native widget instead of a screenshot. "Click here to see the table primitive scroll a million rows" — and it actually does, in your browser, no install. The marketing impact is meaningful.
- **The architectural keep-doors-open discipline pays off.** The renderer abstraction stays clean because we're exercising it. The plugin manifest's `web_behaviour` field exists and is meaningful because we use it. If the team later decides to expand to position C (production embed), the architectural lift is small — most of the shape is already there.
- **Bounded maintenance commitment.** Because the surface is internal, we don't owe third parties a stable contract. We can break it between releases as long as we keep the docs site working. We don't have a public deprecation policy. We don't have to support every browser combination — just the ones the docs site supports.
- **Low marketing risk.** "Carbon-native is desktop-only; the docs site happens to use a render-only build for examples" is a simple message that doesn't dilute the desktop pitch. Nobody who reads the docs walks away thinking "this is a web framework"; they walk away thinking "this is a desktop framework with great docs."
- **An actual competitive lever for adoption.** The first ten minutes of a developer's evaluation include "is there a playground I can poke at?" Having one is a non-trivial axis on which carbon-native looks more credible than rivals (Slint, Iced, Druid) that don't.

**What it costs:**

- **Real engineering effort, even if "internal."** The CanvasKit-or-tiny-skia-WASM compilation, the QuickJS-in-WASM build, the build pipeline integration, the playground UI, the inline editor (Monaco or CodeMirror), the Babel-in-browser pass — this is multiple person-months even for an internal-tier surface. The "internal" qualifier reduces scope but does not eliminate it.
- **The "internal" boundary is hard to defend.** Once the build tooling exists, third parties will find it. Someone will publish a blog post titled "I figured out how to use carbon-native's secret web target" and from then on we're in soft-support mode whether we like it or not. The temptation to publish it as a real product becomes almost irresistible if external users start asking for it.
- **A maintenance bill we can't fully escape.** Even an "internal" web build needs to keep working when CanvasKit ships a security advisory. When Chrome changes its WASM threading defaults. When Safari decides to rate-limit something. The maintenance is real; calling it "internal" is mostly self-deception about who has to do it.
- **Opportunity cost.** Every week spent on the playground tooling is a week not spent on `02-binary-size-and-cold-start/`, on `04-security-and-capabilities/` codegen, on the things that distinguish carbon-native from its rivals. The playground is valuable but it is not the load-bearing thing.
- **A risk that the playground sets expectations the desktop product can't meet.** If the playground demonstrates a beautiful animated table, a developer downloads carbon-native, builds the same table on desktop, and finds it slightly different (or worse, different in ways the docs didn't warn about) — that's a credibility hit. The web and desktop targets are *not* identical, and managing the gap is a UX problem.

**What comparable projects do at this position:**

- **Solid's playground** (`playground.solidjs.com`) — built using Solid itself, runs in the browser, edits-with-live-update, no plugin equivalents needed because Solid is browser-native. The model carbon-native's playground emulates, except carbon-native has to first compile a non-DOM rendering pipeline to the browser, which Solid did not.
- **Svelte's REPL** (`svelte.dev/repl`) — same shape. Built into the docs site. Critical to adoption; widely cited as "the moment Svelte clicked for me" in adoption stories.
- **Vue's SFC playground** — same shape. Important enough that the team maintains it as part of the framework, not as a separate community project.
- **Flutter Web as docs playground** — Flutter ships its own framework on the web specifically *because* the docs need it (DartPad). DartPad is, in essence, a position-B web target; Flutter happens to have also marketed it as a position-C surface, and that broader marketing is where most of Flutter Web's pain comes from. The lesson is: you can have a position-B success without a position-C disaster, but only if you maintain the discipline of not letting the surface escape.

**What this position implies for v1 and beyond:**

- The renderer abstraction stays clean (cost paid in v1; benefit harvested when the web target ships).
- The plugin manifest gets a `web_behaviour` field (`stub` | `error` | `unavailable`); plugins that don't declare default to `error`.
- The CLI grows a `carbon build --target web` verb, possibly behind `--experimental` initially, with documentation that says "this is for the carbon-native docs site; not yet supported for third-party apps."
- The docs playground replaces the static-screenshots-and-mocks fallback with a real running framework.
- The team incurs an ongoing maintenance commitment that is real but bounded; if the docs site can run, the web target is "working enough."
- We still say "carbon-native is desktop-only" in marketing, with a footnote that the docs site happens to use a render-only browser build. The footnote is honest; the headline is unchanged.

**Effort to enact this position:** L, comparable to a major plugin's work. Estimating 8–12 person-weeks for the initial build, then 1–2 person-weeks per quarter for ongoing maintenance and CanvasKit version bumps. The build pipeline work is the bulk; the renderer abstraction discipline is mostly already paid for if we're keeping doors open in v1.

## Position C: embed — ship a fully-supported web target for production embedding, with documented public APIs

The web target is a real product surface. Third-party developers can `carbon build --target web` and ship the output to production. There's documentation, browser-support tables, a deprecation policy, version-skew handling, error UX for unsupported browsers. The use case is full: financial dashboards embedded in news articles, partner-portal widgets, intranet components, marketing-page interactive demos for non-carbon companies that just like the rendering quality. The web target competes with Solid/Svelte/Vue at the margin where teams want carbon-native's specific rendering characteristics (deterministic pixel-perfect output, no DOM diff, the same components that ship desktop) and accept the trade-offs (large WASM blob, no plugins, accessibility caveats).

This is the most ambitious position, and the one that exposes the most surface area for the project to fail on.

**What it buys:**

- **A second product surface.** Carbon-native is not just a desktop framework; it's "build it once, ship it to desktop and to embeds." That dual-surface story is genuinely valuable for some teams — particularly enterprise teams who have a desktop tool and want a web surface that matches.
- **A meaningful market expansion.** The desktop-app-framework market is not enormous (there are maybe 5,000 active companies whose primary product is a desktop app). The embeddable-component market is much larger (every B2B SaaS could conceivably embed something somewhere). If even 5% of the embed market is reachable by carbon-native's specific rendering characteristics, the addressable market roughly doubles.
- **The strongest possible playground story.** If the web target is production-quality, the playground is automatically production-quality. No "this works in the docs but might be slightly different in real apps" caveat.
- **Pressure on the architecture to stay clean.** A production web target is the strongest possible enforcement of the keep-doors-open discipline. Every plugin author thinks about web. Every renderer change is validated against web. The architecture stays honest because there are real users yelling when it doesn't.
- **A marketing differentiator vs Tauri.** Tauri is desktop-only too. If carbon-native ships a credible web embed and Tauri does not, that's a comparison axis where we win cleanly.

**What it costs:**

- **The biggest engineering commitment in this folder.** A production-quality web target is not 8–12 person-weeks. It's 6–18 person-months, easily. It's not just the initial build — it's the documentation, the browser-support matrix, the cross-browser test suite, the perf regression CI, the bug triage, the version-skew story, the deprecation policy, the security review for "WASM running in a tab."
- **A maintenance commitment forever.** Once shipped to production, you cannot un-ship. The web target lives as long as carbon-native does, with full back-compat expectations.
- **Catastrophic dilution risk.** This is the one that matters most. The danger is that a year after shipping, "carbon-native apps" predominantly mean web embeds, the desktop story (which was the entire pitch) becomes secondary, and the team is spending its time on browser-API bugs instead of getting `carbon-mini` to 1.5 MB. The Flutter Web story is exactly this: a web target that consumed engineering oxygen and never quite worked, while the mobile/desktop products it was supposed to complement had to wait.
- **Performance promises that the framework will struggle to keep.** The source material in `production/long-roadmap/03-v3.md` proposes "performance parity within 2× of desktop." This is reckless. CanvasKit (or tiny-skia in WASM) is dramatically slower than native tiny-skia for non-trivial scenes — multiples of 5–10× on large tables, large animations, anything that exercises the rasterizer hard. Promising 2× and shipping 5× is the kind of gap that kills credibility. The detail is in `canvaskit-tradeoffs.md`.
- **Accessibility commitments that are nearly impossible to keep.** A custom-painted canvas surface has no DOM and therefore no native accessibility tree. Screen readers cannot read text in a `<canvas>`. Keyboard navigation does not work by default. Solving this means either generating a parallel ARIA-shaped DOM tree alongside the canvas (Flutter's "semantics tree" approach, which works partially but introduces lag) or shipping AccessKit-in-WASM and routing it through a hidden DOM mirror (untested in practice). This is the single biggest reason Flutter Web has not displaced React for production web work — large customers cannot accept the accessibility regression, and the regression cannot be fully closed.
- **A capability story that confuses users.** On desktop, `@needs(fs.read)` does something specific. On web, it does *nothing useful* — the browser has its own permission system that does not map to `fs.read` at all. Either we silently strip web capabilities (confusing) or we error on them (annoying) or we generate a parallel web-permission story (work-intensive and probably wrong). None of these is satisfying for a production surface.
- **Browser-support matrix forever.** Chrome and Firefox stay current; Safari lags meaningfully on WASM threading and SIMD. Mobile Safari is its own subset. The "supports the last two versions of evergreen browsers" minimum is itself a multi-quarter testing matrix.

**What comparable projects do at this position:**

- **Flutter Web** — the cautionary tale, repeatedly. Shipped, in production, but mostly used inside Google for internal tools. External adoption never reached parity with Flutter mobile. The team has been honest in postmortems that the surface is harder to maintain than they expected and that the perf gap to native React is structural, not closeable.
- **CanvasKit's own demos** — the Skia team ships CanvasKit and shows it off, but does not market it as a complete web framework. The pitch is "use this when you need pixel-precise rendering"; it explicitly is not "use this for general-purpose UI."
- **Yew, Sycamore** (Rust + WASM web frameworks) — these are *DOM-based* WASM frameworks. They render through the DOM, with WASM running app logic. They are fundamentally a different shape from canvas-rendered carbon-native, and they enjoy native accessibility and SEO because they output real HTML. They are evidence that "Rust + WASM in the browser" can succeed; they are *not* evidence that "Rust + WASM + custom canvas rendering" can succeed.
- **Bevy on WASM** — works for game-shaped surfaces (pixel-canvas, 60fps, accessibility-non-critical) and is genuinely useful for that niche. Not used for general productivity UI. Reasonable analogue: if carbon-native's web target shipped, it would succeed in the "looks like a Bevy demo" niche and struggle in the "looks like a Notion page" niche.
- **Figma's web app** — the closest existence proof of "custom canvas-rendered productivity UI in the browser working at scale." Figma works because the team spent enormous effort on accessibility (a parallel DOM mirror), perf (handwritten WASM rendering), and UX polish, over a decade. Not a precedent that says "this is easy"; a precedent that says "this is possible if you spend Figma's resources."

**What this position implies for v1 and beyond:**

- This is not v1 work. It is v3+ work, in the source material's framing, and probably realistically v3 or later in any honest planning.
- The renderer abstraction is rigorously clean; the plugin manifest's `web_behaviour` field is exhaustive; the CLI ships `--target web` as a public, supported surface.
- The marketing message becomes "carbon-native: native desktop + render-only web embed." Two product surfaces, with a clear delineation.
- The team takes on a permanent ongoing maintenance load that is meaningful — probably one full-time engineer's worth of work to maintain, indefinitely.
- The accessibility, capability, and perf stories all need their own deep design work that has not been done.

**Effort to enact this position:** XL, multi-quarter to multi-year. Initial production-quality build is 6–18 person-months; ongoing maintenance is one ongoing FTE-equivalent. This is the one that requires a real funding decision, not just an architectural call.

## Comparison table

| Dimension | A: skip | B: playground-only | C: production embed |
|---|---|---|---|
| Initial effort | 0 | 8–12 person-weeks | 6–18 person-months |
| Ongoing maintenance | 0 | 1–2 weeks/quarter | ~1 FTE indefinitely |
| Docs playground | static / mocked | real, working | real, working |
| Embed marketing demos | screenshots only | real | real |
| Production embed for third parties | no | no (or experimental) | yes |
| Renderer abstraction discipline | relaxed | maintained | rigorous |
| Plugin manifest `web_behaviour` field | absent | present, used internally | present, used by all plugins |
| Marketing message | "desktop framework" | "desktop framework, w/ docs playground" | "desktop + web-embed framework" |
| Accessibility commitment on web | N/A | best-effort, narrow scope | full, hard, ongoing |
| Capability story on web | N/A | strip + warn | full design needed |
| Perf parity claim | N/A | none | 2× is the proposal, 5× is reality |
| Browser-support matrix | N/A | Chrome+Firefox latest | Chrome+Firefox+Safari, last 2 versions |
| Marketing dilution risk | none | very low | high |
| Opportunity cost vs v1 | none | medium | very high |
| Reversibility | hard to add later (cold) | easy to expand (warm) | irreversible once shipped |
| Failure modes | "I want a playground" complaints | "the experimental flag is permanent" | Flutter-Web-shape collapse |

## What the question really is

Stripping away the noise, the question is: **how much engineering capacity are we willing to spend on a non-desktop surface, knowing the desktop story is the whole pitch?**

If the answer is "none, the desktop story is everything": Position A (skip). The cleanest message; the cleanest focus. You give up the playground.

If the answer is "enough to power the docs site and a few marketing demos, but not to support a third-party market": Position B (playground-only). The most pragmatic. You get the playground and you get the keep-doors-open discipline, without the maintenance forever-tail of a production product.

If the answer is "we believe there's a real second market for embedded carbon-native, and we're willing to fund it as a permanent second product line": Position C (production embed). The most ambitious. Highest reward if it works; highest cost if it doesn't.

These are not equally weighted. Position B is the most defensible default if you want a playground. Position A is the most defensible default if you don't think you need one yet. Position C is the most defensible default if you have specific paying customers asking for embedded carbon-native — and probably indefensible without that signal.

## Prior-art summary by precedent

If you index this decision by "which other framework's web story do I want to match":

- **Want to match Slint or Iced**: Position A. No web; small focused desktop framework for a specific audience.
- **Want to match Solid, Svelte, Vue**: Position B. They built playgrounds because they needed them, and the playgrounds turned out to be strategically critical. Note: those frameworks are *natively* browser-shaped, so their "playground" is just running themselves; carbon-native has to compile a non-browser pipeline to the browser to get equivalent.
- **Want to match egui or Bevy**: Position B with a stretch toward C in narrow domains (games, immediate-mode UI) where canvas rendering is acceptable to users.
- **Want to match Flutter**: Position C. Note that Flutter Web is widely judged to have hurt Flutter overall; this is the cautionary path.
- **Want to match Tauri**: Position A. Tauri is desktop-only and has not bled adoption from this. It's a viable position for a framework whose pitch is desktop-shaped.

## My recommendation if you want one

You said don't choose for you, so I won't. But I'll flag where I'd lean: Position B is where this lands for most rationally-weighted projects. The playground value is real. The maintenance bill is bounded. The marketing message stays honest. The architectural discipline pays off whether or not we expand to C later.

Position A is defensible if you genuinely think the playground value is overstated, and if you'd rather not pay even the bounded maintenance cost. Honest position; common in size-disciplined projects (Slint).

Position C is what you'd pick if you had specific design-partner customers asking for embedded carbon-native and willing to fund the work. Without those customers, Position C is mostly a way to discover that browser engineering is harder than it looks.

But the trade-offs are real and the choice is yours. When you've decided, tell me, and I'll write the consequences across the rest of this folder, plus the cross-references in `02-binary-size-and-cold-start/`, `07-renderer/`, `03-plugin-system/`, and `15-documentation-and-onboarding/`.

## Open sub-questions

These are downstream of whichever position you pick. They are not gating the call.

1. **If A: how do we communicate "no" without slamming the door so hard that future about-faces are impossible?** The architectural discipline of "renderer is abstract enough to swap" should probably stay even under Position A, just as a hedge. Worth writing down what we keep doing even though we're not shipping.
2. **If B: what's the experimental-flag policy?** Does `--target web` ship behind `--experimental` permanently, or behind it for two versions and then promoted? "Experimental forever" is dishonest if real users depend on it; "promoted quickly" implies position C.
3. **If B or C: tiny-skia-in-WASM, or canvaskit-wasm?** This is the technical sub-decision in `canvaskit-tradeoffs.md`. The choice has size, perf, and licence implications that differ.
4. **If B or C: what's the QuickJS-vs-V8 call for the JS engine on web?** QuickJS-in-WASM is portable and matches desktop bytecode. Browser-native V8 is faster and free. The trade-off is in `if-we-ship-it.md`.
5. **If C: who's funding it?** A multi-FTE-year commitment needs a paying customer, an explicit fundraise, or an explicit acceptance that this is where engineering capacity goes for the next two years instead of v2 plugin-system work. Without one of those, Position C decays into Position B in practice.
6. **If C: what's the accessibility commitment exactly?** WCAG 2.1 AA? AAA? Best-effort with a documented gap? "Aspires to" without legal backing? This needs a lawyer-checked sentence before shipping.
7. **If B or C: does the playground's source live in this repo or in the docs site repo?** The build tooling has to be somewhere; conventions like Solid's (playground in the framework repo) vs Astro's (playground in the docs repo) have different consequences for release coupling.

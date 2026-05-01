# Choice: do we ship to iOS and Android — and if so, when and at what shape?

This is the load-bearing decision in the mobile epic. Every other file in this folder is downstream of it. It is also the decision with the largest gap between "the technically defensible answer" and "the answer most projects find themselves making" — because most projects in carbon-native's position drift into a half-mobile commitment by accident, neither shipping it well nor disowning it cleanly, and pay for that drift in years.

This document lays out the three real positions. Each one is defensible. Each one is a different product. **It does not pre-decide.** When you've chosen, tell me which position, and I'll write the consequences across the rest of the roadmap, mark this file with the answer, and propagate the implications to every other epic the choice touches.

## What "shipping to mobile" actually means

Before evaluating positions, get clear on what the question is asking. "Mobile support" is not a single deliverable; it's a family of commitments at varying depths.

The shallowest version: a carbon-native app's *source code* compiles cleanly on a mobile build target, even if nobody has ever produced a working binary from it. Effort: weeks. Value: marketing-grade only — "we're architecturally portable" — and almost zero customer-facing value. This is what many frameworks mean when they say "mobile support is on the roadmap."

The next version: a research prototype where a hand-picked subset of carbon-native runs on iOS and Android, well enough to demo the counter app and one stdlib component, on engineer-controlled hardware, with no signed builds and no App Store path. Effort: a quarter of engineering time per platform. Value: architectural validation, demo material, and the option to escalate to GA later without a full rewrite.

The deepest version: GA. Carbon-native is a mobile framework. Real apps ship to the App Store and the Play Store using `carbon build --target ios` and `carbon build --target android`. The plugin set has been re-architected for static linking. Capability codegen produces `Info.plist` and `AndroidManifest.xml`. The framework has lifecycle scopes. The renderer has a GPU backend. The dev loop runs on USB-attached devices. The docs have a mobile track. There is a marketing line that promises mobile parity, and we honor it. Effort: multi-quarter, multi-engineer, fundamentally a second product line. Value: a much bigger market — but a bigger market we are committing to serve.

The three positions below are pinned to these three depth levels. They are not "more or less effort"; they are *different products with different identities*.

## Position A: never — carbon-native is desktop-only forever

The strongest version of this position: carbon-native commits, in writing, to being a desktop-only framework. Mobile is not on the roadmap. Mobile is not in the marketing. The README says "for desktop applications on Windows, macOS, and Linux." The website's hero copy says "the smallest credible desktop framework." When somebody asks "do you support iOS," the answer is "no, and we don't plan to."

This is not a soft "not yet." It's a hard "not ever, by design."

**What it buys.**

Identity clarity is the biggest win. Carbon-native is *not* a generalist framework. Its differentiator on desktop — the 1.5 MB binary, the capability codegen, the CPU-rasterized pixel-identical rendering across all OSes, the JS-without-V8 story — is sharply pointed at desktop's specific shape. Saying "desktop only, always" lets us double down on what makes the desktop story good without diluting it with mobile-shaped compromises. The marketing line is unambiguous. The hiring story is clear. The partner conversations are clean.

Architectural permission to make desktop-only choices. Many decisions get easier if mobile is off the table. Plugin distribution can assume `dlopen` works everywhere. The runtime can assume the user is sitting at a keyboard. The accessibility story can lean entirely on AccessKit and the platform's desktop accessibility APIs. The default capability set can include `shell.spawn` without worrying that mobile platforms forbid it. The framework can assume processes run in foreground until killed by the user, never backgrounded by the OS. Each of those assumptions is a small thing; collectively they shape the design.

Engineering focus. The team's calendar isn't divided between "make desktop better" and "investigate mobile." Every quarter is desktop quarter. The bug backlog is desktop bugs. The dogfooding apps run on desktop. Carbon-native's desktop story improves faster because nothing else is competing for attention.

Marketing honesty. When carbon-native ships at v1 and somebody asks "what about mobile," the answer "this is a desktop framework" is more credible — and more pleasant to deliver — than "we're working on it" repeated annually for five years. Frameworks that overpromise mobile and underdeliver erode trust slowly; the React Native web target took six years to be credible, the Flutter desktop target took five, and both projects spent those years apologising for unmet timelines.

**What it costs.**

Market ceiling. The biggest cost. There is no plausible accounting under which "desktop-only forever" reaches as many developers as "desktop and mobile." JS developers building cross-platform apps will pick a framework that lets them target their phone too. Framework choices in 2026 increasingly assume mobile is a target somebody will eventually want; opting out of that assumption is opting out of a real slice of the market. How big a slice depends on the audience — internal corporate tools, design tools, developer tools tend to be desktop-only by nature; consumer-facing apps tend to want mobile. Carbon-native's target audience is the former more than the latter, but the former is smaller.

Recruiting story. Some engineers will not work on a framework that pre-commits to never targeting mobile. Mobile is the platform most users actually use. "We're building a desktop framework" sounds, to some engineers, like building a fax machine — defensible, but not the future. The hiring funnel is narrower.

Reversal cost. If we commit "desktop-only forever" in marketing, and three years from now a paying enterprise customer makes a multi-million-dollar offer contingent on iOS support, reversing the commitment is expensive. Every blog post, every README, every conference talk that said "desktop-only, by design" is now a crow we have to eat. The technical reversal is solvable; the marketing reversal is harder.

What it locks us out of. Lots. Education-market apps (every iPad in every school). Field-tools apps (warehouse scanners, healthcare tablets, retail point-of-sale). Consumer-prosumer apps that want a desktop and mobile presence (Notion, Linear, Figma — all of them ship mobile companion apps). Each of these is a market we'd be conceding to Tauri (which is making mobile noises), Electron (which has mobile via Capacitor), Flutter (which is mobile-native), or React Native (which is mobile-native). Some of those markets we cannot serve well anyway because of our other constraints. But "we cannot serve them" is a different statement than "we have explicitly decided not to serve them."

**What comparable projects have done.**

Pure desktop-only frameworks exist and survive: Iced, Druid, egui, Slint (mostly), Avalonia (now adding mobile). They tend to be smaller in audience. None of them is a household name in the way Electron or Flutter are. The ones that survive long-term tend to be ones with a clear non-mobile niche — game tools, scientific UIs, design utilities — where mobile would have been a bad fit anyway.

The cleanest precedent is **Iced**: pure-Rust GUI, desktop-only, never promised mobile, has a small but loyal audience. Their identity is clear; their roadmap is clear; nobody is upset that Iced doesn't run on iPhone. The cost is that Iced is not a category-defining framework; it is a tool for a specific kind of project.

The cautionary contrast is **Tauri**, which started desktop-only, hedged for two years on mobile, finally announced Tauri Mobile in 2022, and as of 2026 is still working through the alpha-shaped problems. Tauri has paid the cost of not committing in either direction. Some Tauri users are angry the mobile story is incomplete; some are angry the team is investing in mobile at all instead of fixing desktop pain. Both groups feel betrayed. This is the failure mode of *not* picking Position A clearly when you should have.

**Effort to commit to this position.** Zero engineering. Some marketing copy. Some conference-talk language. The cost is in what you give up, not in what you build.

## Position B: prototype-only — research-grade work in v2 if budget

The middle position: carbon-native ships v1 as desktop-only, and in v2 — *if budget allows and only if a clear sub-team is funded* — does a research-grade prototype targeting iOS, with Android trailing. The prototype is explicitly not GA. There is no App Store path. There is no plugin marketplace for mobile. The demo apps (counter, the kitchen-sink sample) are confirmed working on a real iPhone and a real Pixel. That's it.

The prototype's purpose is *validation*: prove that the architecture survives mobile constraints. Find out if QuickJS is still fast enough when running off battery. Find out if tiny-skia's CPU rasterizer is acceptable on a 460 ppi screen at 120 Hz. Find out where the plugin model breaks. Find out what the capability-to-permission mapping looks like in practice. Find out, at minimum cost, whether the GA decision in v3 (or v4, or never) has any chance of working.

This is what `carbon-ideas/production/v2/08-mobile-prototype.md` proposes, in slightly different words. It is also what Tauri did informally in 2021 — internal mobile experiments that informed Tauri Mobile's 2022 announcement.

**What it buys.**

Optionality. The biggest win. By the end of v2, we know whether GA is feasible. If the prototype shows the architecture is fundamentally desktop-shaped and mobile would require a rewrite, we have empirical grounds to commit to Position A from a position of strength: "we tried it; here's what it looks like; we're going desktop-only." If the prototype shows mobile is largely a matter of platform plumbing on top of an architecture that survives intact, we have empirical grounds to commit to Position C: "we have a working prototype; we know what GA costs; here's our v3 commitment."

Architectural honesty. Some decisions in v1 — particularly the ones in `keep-doors-open-rules.md` — have small costs to keep mobile-feasible and large costs to add later. Doing the prototype in v2 forces us to actually use those abstractions on a non-desktop target, which surfaces the cases where the abstraction was wrong. Without a real second target, the abstractions are theoretical and tend to leak desktop assumptions silently.

Hiring and partnership. "We have a research-grade iOS prototype" is more recruitable than "we never plan to leave desktop," and more honest than "we plan to ship iOS in 2027." It signals a team that's serious about engineering rigor without overclaiming. It also gives partners (educational institutions, embedded-OS vendors, internal-tools customers) something concrete to evaluate without committing them to a GA path that doesn't exist.

Marketing flexibility. The website can say "desktop now, mobile in research" without lying. We're allowed to demo the iPhone build at a conference. We're allowed to write a blog post about what we learned. We're not allowed to put "iOS" in the marketing top-line, because we haven't shipped it.

**What it costs.**

Engineering quarter. The prototype is not free. A realistic estimate, based on similar work at Tauri, is one full-time senior engineer for one calendar quarter for the iOS prototype, plus some support from the renderer and plugin teams. Android trails by another quarter. Two engineer-quarters total, optimistically. Three or four if the architecture surprises us in unfortunate ways. This is real time that isn't going into desktop polish.

Scope creep risk. Prototypes have a tendency to become products. Once an iOS prototype works at all, somebody internal will demo it and somebody external will ask if they can use it. If we say yes, we've drifted into Position C without committing to it; we now have users on a research-grade thing that the team isn't promising to maintain. If we say no, we have to keep saying no in increasingly awkward conversations. Either path costs goodwill or focus.

Half-commitment messaging risk. "We have a prototype" sounds, to some audiences, like "we're shipping mobile soon." It will get reported as such. Six months later when nothing has shipped, the audience feels misled. Honest communication takes effort and is partially out of our control. Tauri Mobile's "alpha" framing has been somewhat compromised by over-eager community framings of "Tauri now does mobile" — the project has had to spend cycles tamping down that interpretation.

Maintenance tax. Even a "frozen" prototype isn't free. Every kernel change has to either keep the prototype building or explicitly break it; either way is engineering effort. Six months in, the prototype is either kept current (cost) or has bit-rotted (now we have to redo it before it can teach us anything). Most prototypes that aren't either committed-to or killed end up in a third state: limped along by one engineer's force of will, valuable to nobody, dragging on quarter after quarter.

**What it locks us out of doing instead.**

The two engineer-quarters spent on iOS prototype are two engineer-quarters not spent on something else. Concretely, the things that would have happened in those quarters:

- More robust subprocess plugin tier (`03-plugin-system/sandboxing-tiers.md` — currently v2+).
- A more thorough text-shaping story (rustybuzz + cosmic-text on Linux/Windows; we have a placeholder).
- Catching up to Tauri on enterprise features (MDM-aware bundles, SBOM emission, SLSA L3 attestation).
- Polish on the dev loop: faster HMR, better error UX, more editor integrations.
- The web target prototype in `13-web-migration/`, which is a smaller commitment with a different audience.

Pick any one of those and the comparison is "work that all current users want done" vs. "work that future possible users might want." The argument for prototype-only mobile is *real, but it's an investment in optionality, not in current users.*

**What comparable projects have done.**

The cleanest precedent is the **Tauri Mobile alpha** trajectory: Tauri spent 2021–2022 on internal prototyping, announced the alpha in 2022, and as of 2026 is still iterating toward stability. The lesson is mixed: the prototype clearly informed the architecture (Tauri Mobile's plugin model is significantly different from Tauri Desktop's, in ways the prototype taught), but it also drifted into the "alpha-forever" trap that this position is supposed to avoid.

**Compose Multiplatform** took the opposite trajectory: Kotlin-team-funded, mobile-first (Android was native, iOS was the new target), and committed to GA from the start. They don't have a "research-grade" phase because they had the resources to skip it. Their architecture (Kotlin + Skia via Skiko on iOS) is the closest precedent for what carbon-native's mobile shape would be — but they had Google funding it, which we don't.

**Slint** has experimental mobile support that is explicitly research-grade and has been for years. The Slint team is small; the mobile work has been done by a couple of people on the side. The result is honest about being incomplete, but also stuck in incompleteness. Slint's situation is closest to ours if we go this route — small team, hedged commitment, mobile work is real but never the priority.

**Effort to commit to this position.** Zero engineering for v1; v2 cost is one engineer-quarter (iOS) plus possibly a second (Android) plus ongoing support. The commitment is real but bounded if we hold the line on "research-grade only."

## Position C: GA — actually ship to users with feature parity

The strongest position: carbon-native is a desktop *and* a mobile framework. v3 ships iOS GA. v3.1 or v3.2 ships Android GA. There is `carbon build --target ios` and `carbon build --target android`. The capability codegen emits `Info.plist` and `AndroidManifest.xml`. Real customer apps ship to the App Store and Play Store. The marketing top-line is "carbon-native runs on Windows, macOS, Linux, iOS, Android." There is a mobile track in the docs, mobile templates in `carbon create`, mobile-specific stdlib variants, and mobile-specific lifecycle in Char.

This is the trajectory `carbon-ideas/production/long-roadmap/03-v3.md` lays out. It's also what Flutter, React Native, Compose Multiplatform, and (to a lesser extent) Tauri have committed to.

**What it buys.**

Market scale. The ceiling is much higher than desktop-only. Mobile is where users are. A framework that targets desktop and mobile is, at minimum, a candidate for any cross-platform app project; a framework that doesn't is filtered out at the first decision point of most cross-platform projects. The audience for "JS developer wants to build a cross-platform app and would consider carbon-native" expands by an order of magnitude or so when mobile is a real target.

Marketing surface. "Build once, ship to desktop and mobile" is a category-defining promise that has carried Flutter and React Native through years of pain. Carbon-native's specific differentiators (1.5 MB on desktop, capability codegen, CPU rasterization) become *one* axis among several rather than the whole pitch. We're competing in the cross-platform-framework category instead of the niche-desktop-framework category. The competition is harder, but the prize is bigger.

Architectural rigor. Forcing the framework through a second platform exposes assumptions ruthlessly. Things we got wrong on desktop because we never had to think about them — JIT-vs-AOT JS, foreground-vs-background lifecycle, dynamic-vs-static plugin loading, multi-window-vs-single-window assumptions — become visible. The framework that emerges from honest cross-platform work is better-designed than one that didn't.

Defensibility. A desktop-only framework is replaceable by every other desktop framework. A desktop-and-mobile framework is replaceable only by other cross-platform frameworks, of which there are fewer. The competitive moat is wider.

**What it costs.**

Money. A lot. Honest accounting: GA mobile is a multi-engineer, multi-quarter, multi-year effort. The Flutter team spent five-plus years getting mobile to high quality, with Google's funding and a team that started larger than carbon-native's whole team. React Native spent six years before web/desktop were credible afterthoughts, and they had Meta's funding. Tauri Mobile is in year four of alpha. The prior art doesn't have a single example of a cross-platform GUI framework reaching mobile GA in less than two years from a starting point comparable to ours, and most took longer.

In hard numbers, drawing from `cost-and-timeline.md`: GA mobile is somewhere between four and twelve engineer-years of work, depending on how aggressive we are about feature parity, plugin set parity, and platform-specific UX. That's two to six engineers for two years, or one to three engineers for four years. Carbon-native today does not have that team. Hiring that team is its own multi-quarter project.

Identity dilution. The desktop story changes if mobile is also being shipped. The 1.5 MB binary line becomes "1.5 MB on desktop, ~10 MB on mobile" — still defensible but no longer punchy. The CPU-rasterized story has to coexist with a GPU backend for mobile (or a battery-cost asterisk). The plugin distribution story bifurcates (dynamic on desktop, static on mobile). The capability codegen story gains a per-platform-mapping section. Every line of marketing copy has to handle the mobile case. Every doc has a mobile sub-section. This is not fatal, but it changes what carbon-native *is*.

The desktop story slows down. Whatever team capacity goes into mobile doesn't go into desktop. Desktop polish — the things that make carbon-native's *desktop* story actually good — slows down for the duration of the mobile work. This is where Flutter's desktop story still feels inferior to its mobile story; the mobile work consumed the team's design bandwidth.

App Store risk. Apple has historically allowed third-party JS engines and rendering frameworks for app-internal use, but the ground shifts. A 2027 review-team interpretation could decide that QuickJS-running-bytecode-bundled-in-the-IPA looks too much like dynamic code execution and reject carbon-native apps en masse. The risk is real, low-probability, and uncontrollable. Frameworks with App Store dependencies live with this; the cost is a permanent unknown variable in the roadmap.

Plugin ecosystem fork. The desktop plugin model and the mobile plugin model are different. The first works via `dlopen`; the second works via static linking baked at build time. A plugin author either writes for both (twice the work) or for one (and explains why it doesn't work on the other). The plugin marketplace either lists "desktop-and-mobile" plugins (the well-tested few) or splits into desktop and mobile sections (confusing, fragmenting). Tauri Mobile is dealing with this right now and it's the source of much of their plugin-availability pain.

**What it locks us out of doing instead.**

The two-to-four years of mobile work is two-to-four years not spent on:

- **Web target work** (`13-web-migration/`). A render-only WASM target is a smaller and possibly more useful direction for the playground and demos than mobile.
- **AI tooling** (`14-ai-and-tooling/`). The DSL is already LLM-friendly; first-party AI codegen could be a bigger leverage point.
- **Enterprise features**: MDM bundles, SSO/OIDC for plugin registries, SBOM emission, SLSA L3, audit-log shipping. The enterprise story is what wins paying customers.
- **Performance**: actually hitting 60 Hz with text shaping enabled on a Linux laptop with five plugins loaded. The desktop story's bet 2 (CPU rasterization is fast enough) needs evidence we don't have yet.
- **Distribution**: signed installers, updaters, code-signing across all platforms, rollback. This is what makes the desktop story shippable, and it's all `09-distribution-and-updater/` work, much of which hasn't started.

GA mobile is a real choice between making carbon-native good at its current niche and making it big at a new one.

**What comparable projects have done.**

**Flutter** is the strongest precedent. Mobile-first since 2017, Skia-backed renderer, Dart language. Their architecture is a successful proof that "Skia + a non-DOM language + native-feeling UIs across mobile and desktop" can work — but they took a huge team-decade to make it work, and their desktop story is still considered a port. The lesson: the architecture is feasible; the cost is enormous; the desktop story always lags the mobile story when you start mobile-first.

**React Native** is the cautionary precedent. Mobile-first since 2015, JSI architecture (which we're loosely inspired by), eventually grew web and desktop targets via community work that took years to mature. The lesson: starting mobile-first locks you into mobile-first assumptions that haunt every other target. We'd be doing the opposite — desktop-first, then mobile — which has its own version of the same problem (the mobile target inherits desktop assumptions that don't fit).

**Compose Multiplatform** is the most architecturally similar precedent. Kotlin + Skia (via Skiko) on Android, iOS, desktop. Their iOS story is GA as of 2024-ish, after years of work. The architecture survived; the team that made it survive was a JetBrains/Google co-funded effort. Carbon-native at our team size cannot replicate Compose's trajectory in Compose's timeline.

**Tauri Mobile** is the in-progress precedent. Started 2022, still alpha-flavored as of 2026. Their plugin gap is the lesson: mobile plugins have to be written separately from desktop plugins because of static-linking and platform constraints, and the plugin authors haven't kept up. Tauri Mobile users pivot back to native or to Flutter when they hit "the plugin I need doesn't exist for mobile yet." This is the failure mode of GA-without-the-plugin-set-being-ready.

**MAUI** (Microsoft's successor to Xamarin) is the failed-to-launch-cleanly precedent. Microsoft committed to GA across desktop and mobile; the result has been technically capable but commercially anemic, with developers preferring Flutter or React Native for cross-platform work. The lesson: even Microsoft money does not guarantee that "we built a credible cross-platform framework" translates into "developers pick it." Mindshare is a real cost on top of engineering.

**NativeScript** is the obscured precedent. Mobile-first JS framework, never reached the audience of React Native, but technically capable. Lesson: in cross-platform JS framework category, the second-place finisher is much smaller than the first.

**Effort to commit to this position.** Multi-quarter, multi-engineer, fundamentally a second product line. The realistic floor is two engineers full-time for two years, optimistically; the realistic ceiling is four engineers for four years. See `cost-and-timeline.md` for the breakdown.

## Comparison table

| Dimension | A: never | B: prototype-only | C: GA |
|---|---|---|---|
| v1 cost | 0 | 0 (just `keep-doors-open-rules.md`) | 0 (still v3+) |
| v2 cost | 0 | ~2 engineer-quarters | 0 |
| v3+ cost | 0 | ongoing maintenance trickle | 4–12 engineer-years total |
| Marketing top-line | "desktop, by design" | "desktop now, mobile in research" | "cross-platform desktop and mobile" |
| Audience size | small but defined | small but with optionality | large but contested |
| Identity clarity | very high | medium | low at first, sharper if it works |
| Reversal cost | high (eat the marketing) | low (we said "research") | very high (existing mobile users) |
| Risk profile | low (if you accept the ceiling) | medium (drift risk) | high (commitment risk) |
| Locks us out of | mobile market entirely | nothing irreversibly | many other v3 investments |
| Closest precedent | Iced | Tauri Mobile pre-2022 | Flutter, Compose Multiplatform |
| Failure mode | "we should have done mobile" regret | indefinite alpha-forever drift | desktop story atrophies, mobile never catches up |

## What the question really is

Stripping away the noise, the question is: **what kind of company is carbon-native trying to be?**

If the answer is "a niche desktop framework with sharp identity and a committed core audience": Position A. The smaller audience is a feature, not a bug.

If the answer is "a desktop framework that wants the option to grow, and is willing to pay engineer-quarters in v2 for that option without making firm promises": Position B. Most pragmatic for a project that doesn't yet have certainty about its identity.

If the answer is "a cross-platform framework that competes with Flutter and React Native in the same category and is willing to commit the multi-year engineering investment that requires": Position C. Highest ceiling, highest cost.

These are not technical choices. They are product-strategy choices that have technical consequences. The v1 work is the same in all three positions (modulo `keep-doors-open-rules.md`); the divergence is what happens after v1 ships.

## Marketing implications by position

**Position A.** Marketing copy commits to desktop. Conference talks frame carbon-native as "the desktop framework that makes Tauri's compromises unnecessary." The "compared to" docs page calls out Flutter and React Native as different products serving a different audience. The README's first sentence has "desktop" in it. There's no mobile section. There's no "coming soon" anywhere about mobile. This is liberating but final.

**Position B.** Marketing copy stays carefully neutral. "Carbon-native is a desktop framework" remains the headline; "Mobile is in research" is a footnote in the FAQ. Conference talks may demo the iOS prototype as engineering content, never as a product announcement. Sales conversations get a careful answer: "We have an iOS prototype but no GA timeline." The narrative cost is that "neutral" is harder to communicate than "committed"; some audiences will hear "research" as "soon" and we have to keep correcting them.

**Position C.** Marketing copy promises mobile. There is an iOS roadmap with quarterly milestones. There is an Android roadmap with quarterly milestones. The README's first sentence has "cross-platform" in it. The website has a /mobile page. Conference talks position carbon-native as a Flutter alternative (or a React Native alternative). The narrative is clean if we deliver; it's catastrophic if we don't, and "delivering" is two-to-four years of expensive work where every quarter is judged against the promise.

## Prior-art summary by precedent

If you index this decision by "which other framework's trajectory do you want to match":

- **Want Iced's trajectory** (small, sharp, beloved by its niche): Position A.
- **Want Tauri Mobile's trajectory** (alpha-shaped, perpetually in motion, complicated relationship with the audience): Position B.
- **Want Flutter's trajectory** (a category-defining cross-platform framework that took a decade to reach the desktop quality their mobile already had): Position C.

Note that none of these are clean wins. Iced is small; Tauri Mobile is messy; Flutter is enormous but took enormous resources to get there. Pick the failure mode you can live with — the failure mode of being too small, the failure mode of being too hedged, or the failure mode of being too ambitious.

## My read if you want one

You said don't choose for you, so I won't. But I'll flag where the evidence leans:

The case for **A** is strongest if (a) we believe carbon-native's competitive niche is genuinely desktop-shaped and the architectural differentiators don't translate to mobile, and (b) we'd rather be excellent at one thing than mediocre at two. Iced is a real precedent; not every framework needs to be Flutter.

The case for **B** is strongest if we think the v3 decision (GA or kill) deserves to be made on evidence, not on speculation, and we have one engineer-quarter of v2 budget to buy that evidence. The risk is the prototype-forever drift; the mitigation is being honest about scope from day one.

The case for **C** is strongest if (a) we have funding, (b) we have a customer asking for it concretely, and (c) we believe carbon-native's identity is "cross-platform framework" rather than "tiny desktop framework." This is the hardest position to commit to honestly because the cost is real and the timelines comparable projects have hit are sobering.

If forced to pick, my reading is that **B** is the lowest-regret choice for a project that doesn't yet have a clear answer to "what kind of company are we." A is final and might be too final. C is huge and might be too huge. B costs a quarter and produces evidence that lets the v3 decision be informed instead of speculative. But that's a recommendation under uncertainty, and the uncertainty is exactly what the user is paid to resolve.

## Open sub-questions

Whatever position you pick, these need answers next:

1. **If A: do we put "desktop-only" in the README's first paragraph, or in a separate "Scope" section?** The first is louder; the second is cleaner. Recommendation depends on how strongly you want to deflect the recurring "what about mobile" question.
2. **If B: what's the explicit kill criterion for the prototype?** "If by end of v2 the prototype shows a fundamental architectural mismatch, we commit to A." Without a kill criterion, B drifts into perpetual alpha. Define it before starting.
3. **If C: which platform first, iOS or Android?** iOS first is the standard answer (smaller test matrix, BSD-flavour Unix easier from macOS, Skia validated via Flutter). Android first is defensible if the target audience is education or emerging-markets. The default should be iOS unless there's a specific reason otherwise.
4. **If C: do we hire for it, or stretch the existing team?** Stretching is how Tauri Mobile got into perpetual alpha. Hiring is expensive and slow. There's no third option that I'm aware of.
5. **For all three positions: how do we communicate the answer?** The choice of A/B/C is incomplete without a communication plan. Position A needs a "why we're not doing mobile" blog post. Position B needs FAQ language that doesn't drift over time. Position C needs a multi-year roadmap that doesn't slip.

These can wait until you've picked a position. They cannot wait long after.

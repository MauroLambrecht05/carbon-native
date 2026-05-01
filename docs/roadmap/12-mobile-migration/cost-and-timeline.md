# Cost and timeline: what shipping mobile would actually cost

This file is the dollars-and-quarters version of the scope question. It exists because the abstract framing in `scope-question.md` is easy to read past — "GA is multi-quarter, multi-engineer" — without the numbers feeling concrete. Concrete numbers are uncomfortable; that's the point. A decision to ship mobile is a decision to spend a specific amount of engineering time, on a specific timeline, with specific opportunity costs. This file is the accounting.

The numbers below are estimates, drawn from comparable projects. None of them should be treated as precise. They should be treated as *the right order of magnitude*. If after reading this file the user thinks "those numbers are too high," that's a reasonable disagreement; if the user thinks "those numbers are about right," that's the operative case for understanding the cost.

## The base unit: the engineer-quarter

Throughout this file, costs are measured in engineer-quarters. One engineer-quarter is one full-time senior engineer working for one calendar quarter (about 12-13 weeks of effective time, accounting for meetings, code review, planning, etc.). A team of two engineers for one quarter is two engineer-quarters. A team of one for two quarters is also two engineer-quarters. The math is linear under the simplifying assumption that engineer time is fungible — which it isn't really (you can't split mobile platform porting between four random engineers and get four times the speed), but it's close enough for budgeting.

The senior engineer in this accounting is someone who could pick up a new platform within a quarter — knows Rust well enough to navigate the kernel, has shipped mobile apps before (or learns iOS development quickly), can read and write `xcodebuild` / Gradle config without panicking. This is *not* an entry-level engineer rate. Junior engineers can productively work on the project, but the cost calculus assumes the bulk of the architectural work is done by senior engineers.

In dollar terms, depending on geography: US senior engineers are $50-90k per quarter loaded cost; European senior engineers $35-60k; Eastern European or Latin American senior engineers $20-40k. A single engineer-quarter is somewhere between $20k and $90k, with most likely cases in the $40-60k range for the kind of team carbon-native would assemble.

This means a five-engineer-quarter project is somewhere between $100k and $450k of engineering cost, plus management overhead, plus tooling, plus the iOS-and-Android device matrix to test on. Real numbers, real budgets.

## Position A — never: zero engineering cost

Position A in `scope-question.md` (never ship mobile) has zero engineering cost. The marketing copy commits to desktop. The README's first sentence says desktop. There is no mobile work. The cost is entirely in the *opportunity cost of the foregone audience*, which is real but not budget-line-item.

There is one small ongoing cost worth mentioning: continuing to follow `keep-doors-open-rules.md` even under Position A. The rules cost a few engineering weeks across v1; that cost is already accounted for in v1 estimates and is justified by non-mobile reasons (testability, capability hygiene, plugin model flexibility). So it's not a *mobile* cost; it's normal v1 work.

Total Position A engineering cost: 0 engineer-quarters.

## Position B — research prototype: 2 to 4 engineer-quarters, plus drift

Position B is the v2 research prototype: prove the architecture survives mobile, demo the counter app on real hardware, learn what the GA decision would actually entail.

### What's in scope for the prototype

- The kernel compiled for `aarch64-apple-ios` and successfully running on a real iPhone (simulator + device).
- The kernel compiled for `aarch64-linux-android` and successfully running on a real Android device.
- One demo app (the counter app, plus probably a more complex stdlib showcase like the virtualised table from `carbon-ideas/production/v2/08-mobile-prototype.md`) running at acceptable framerate on both platforms.
- A `carbon build --target ios` and `carbon build --target android` flag that produces a usable binary, even if not signed for the App Store.
- A skeleton capability-mapping for the platform permissions that the demo apps need.
- Touch-event routing — at minimum single-touch tap and scroll. Multi-touch can be a nice-to-have.
- A handful of architectural decisions made and documented: how plugin static-linking works in practice, what the lifecycle hook shape looks like, where Skia-vs-tiny-skia bifurcates.

### What's not in scope for the prototype

- App Store submission. No signing, no entitlements review, no TestFlight.
- Production-quality plugin set. Most plugins won't work; the ones that do will be hand-ported.
- Native-feeling UX. No iOS swipe-back gestures; no Android Material navigation; no platform-typical scrolling inertia. The prototype proves rendering and input work; it doesn't prove they feel right.
- Multi-engine coexistence (UIKit interop, native compositor bridging). That's a deep architectural problem that prototype scope explicitly defers.
- Battery-life or performance optimization beyond "doesn't actively melt the phone."
- Hot reload over USB / wifi.
- Documentation. The prototype is internal; no external-facing docs.

### Realistic engineering cost

The iOS prototype, alone, drawing from comparable projects:

- **Kernel cross-compilation and build pipeline integration:** ~2 weeks. Most of the work is making `cargo` produce an `aarch64-apple-ios` build that links cleanly. tao doesn't support iOS, so the windowing layer needs replacement with a UIKit-shim — call it 1 week of skeletal work, more if it surprises.
- **Renderer port (Skia GPU backend on iOS, surface-to-CADisplayLink wiring):** ~3 weeks. tiny-skia probably stays on the CPU path; for performance reasons, real Skia GPU might be needed. Either way, the CADisplayLink-driven frame loop is new code.
- **Touch event routing:** ~1 week. Single-touch is straightforward; multi-touch is a separate week if scoped in.
- **Plugin static-linking adaptation:** ~2 weeks. Existing plugins won't work without modification. The prototype scope includes 2-3 plugins ported.
- **Demo app porting and platform-glue debugging:** ~2-3 weeks. The counter app has assumptions that break on iOS (window title, file system paths, etc.); finding and fixing them is iterative.
- **Build system glue (`xcodebuild` invocation, asset bundling, Info.plist generation):** ~2 weeks.
- **Surprise budget for things we can't anticipate:** ~2-3 weeks. There will be at least one architectural surprise per quarter of mobile work.

Total iOS prototype: ~13-16 weeks of focused work. **One engineer-quarter, optimistically; two if anything goes wrong.**

The Android prototype, building on the iOS work:

- Cross-compilation and build pipeline: ~2 weeks (analogous to iOS, slightly different toolchain).
- Renderer (Skia GPU on Android, Choreographer-driven frame loop): ~3 weeks.
- JNI shim for plugins (more complex than iOS's static-linking): ~3 weeks.
- Activity lifecycle and SurfaceView integration: ~2 weeks.
- Plugin re-porting for the JNI boundary: ~2 weeks (some work shared with iOS, some platform-specific).
- Demo app and platform-glue: ~2 weeks.
- Surprise budget: ~2-3 weeks.

Total Android prototype: ~14-17 weeks. **Slightly larger than iOS, because Android is harder; one engineer-quarter is optimistic, 1.5 is realistic.**

**Realistic Position B cost: 2.5 to 3.5 engineer-quarters of focused work**, assuming a single contributor on each platform with some shared engineering for cross-cutting concerns. If the work is parallelised across two engineers, calendar time is shorter but engineer-quarter count rises slightly due to coordination overhead.

In dollar terms: **$60k–$300k of engineering cost** depending on team geography. Plus tooling (a couple of test devices, maybe $2k). Plus management time supervising the work. Call it $80k-$350k all-in.

### The drift cost (the real budget killer)

The 2.5-3.5 engineer-quarters figure is the *focused work* cost. The actual cost is higher because of drift:

- **Maintenance.** Once the prototype exists, every kernel change has to either keep it building or explicitly break it. Keeping it building is engineering effort *every quarter*, on top of the focused work. Estimate: 0.25-0.5 engineer-quarters per year of ongoing maintenance.
- **Communication.** Conference talks, blog posts, FAQ updates explaining "this is research-only." This is product-marketing time; not engineer time, but it's a budget item.
- **Scope-creep risk.** Once the prototype works, somebody (internal or external) will demo it and somebody will want to use it. Saying "no" politely takes time. Saying "yes" turns Position B into Position C without the budget for it.
- **Surprises during graduation.** If after the prototype the team decides "yes, GA is feasible," the GA work begins from where the prototype left off — but most of the prototype code is throwaway. The prototype exists to *learn*, not to be the foundation of the GA build. This is fine, but it means the prototype's engineer-quarter cost is largely sunk; it doesn't reduce the GA cost meaningfully.

**Realistic total Position B cost over two years: 4-6 engineer-quarters**, accounting for focused work plus maintenance plus drift.

## Position C — GA: 12 to 30 engineer-quarters over 2-4 years

Position C is the deep commitment: real users, real apps, real App Store submissions, real plugin-ecosystem parity. The engineering cost is much larger and harder to estimate precisely; the bands below are wide on purpose.

### What's in scope for GA

- A production-quality kernel build for `aarch64-apple-ios`, `aarch64-linux-android`, plus iOS simulator builds (`x86_64-apple-ios` and `aarch64-apple-ios-sim`).
- The full build pipeline supporting `carbon build --target ios` and `--target android`, producing signed `.ipa` and `.aab` artifacts.
- App Store submission tooling: `carbon publish --target ios` handles metadata, asset bundles, TestFlight upload, App Store Connect API integration. Same for Play Store.
- Capability codegen producing `Info.plist` and `AndroidManifest.xml` from the lockfile, including proper purpose strings for the capability prompts.
- The plugin set ported. At minimum, the v1.0 first-party plugin set (fs, http, dialog, clipboard, updater, tray-equivalent, menu-equivalent, notifications, sqlite — see `11-stdlib/`). Each plugin has to be analyzed, adapted to the static-linking model, and tested.
- Native-feeling UX: iOS-typical gestures (swipe-back, pinch, pan), Android navigation idioms (back button, system bars), platform-correct keyboard avoidance, scroll inertia matching the platform's expectation.
- Lifecycle handling: backgrounding, suspension, foregrounding, OS-initiated termination. Char's reactive scopes need lifecycle hooks (`onSuspend`, `onResume`).
- Touch input: full multi-touch, gesture recognition, tap-vs-drag disambiguation.
- Accessibility: integration with VoiceOver (iOS) and TalkBack (Android), which is structurally different from desktop AccessKit.
- Hot reload over USB / wifi: the dev loop has to work on a connected device.
- Devtools: USB-attached CDP debugger, performance profiling on device.
- The mobile track in the docs: tutorials, mobile-specific recipes, the "compared to React Native / Flutter" page.
- Mobile templates in `carbon create`: at minimum a `mobile` template, ideally separate `ios` and `android` templates.
- Production polish: app icon generation (multiple sizes), splash screens, launch images, dark-mode support per platform.

### Engineering cost — iOS GA

Drawing from comparable projects (Tauri Mobile's iOS work, Compose Multiplatform's iOS port):

- **Renderer GA-quality on iOS.** The prototype uses CPU rasterization or basic Metal; production needs proper Skia/Metal, with shader precompilation to avoid first-frame stutter (this is what drove Flutter to build Impeller). Realistic estimate: **3-5 engineer-quarters** for renderer engineering alone.
- **UIKit interop / hybrid surface model.** Pure Skia rendering on iOS hits walls — text input, scroll inertia, accessibility, system widgets. Production-quality means embedding UIKit views inside Skia surfaces, or vice versa. This is the "multi-engine coexistence" idea from carbon-ideas's v3.2. Realistic estimate: **2-3 engineer-quarters**.
- **Plugin ecosystem port.** Each first-party plugin has to be ported. Some are easy (`carbon-clipboard` is a thin wrapper around UIPasteboard); some are hard (`carbon-http` needs to negotiate iOS's URLSession vs the existing reqwest dependency; `carbon-sqlite` works largely as-is). Estimate: **2-3 engineer-quarters** for the v1 plugin set, more if the set grows.
- **Build pipeline and signing.** `xcodebuild` integration, code-signing automation, App Store Connect API, TestFlight pipeline. Estimate: **1-2 engineer-quarters**.
- **Capability codegen extension.** `Info.plist` emission, purpose-string derivation, runtime permission prompt integration. Estimate: **0.5-1 engineer-quarter**.
- **Lifecycle scopes in the framework.** Char gains `effect.foreground` / `effect.background`. Components need to handle suspension. Estimate: **1 engineer-quarter**.
- **Touch / gesture recognition.** Tap, drag, pinch, pan, long-press, swipe — both raw events and recognised gestures. Estimate: **1-1.5 engineer-quarters**.
- **Accessibility integration.** VoiceOver bridging is non-trivial; the current AccessKit-based desktop story does not directly carry over. Estimate: **1-2 engineer-quarters**.
- **Documentation, tutorials, templates, recipes.** Estimate: **1 engineer-quarter** (largely tech-writer time, but needs engineering review).
- **Bug fixing, polish, App Store review iterations.** Estimate: **2-3 engineer-quarters** (this is always the biggest underestimate; padding it).

Total iOS GA: **15-22 engineer-quarters of focused work**, or **3-5 engineer-years**. With a 2-engineer team that's 1.5-2.5 calendar years; with a 3-engineer team, about 1-1.5 calendar years.

### Engineering cost — Android GA

Android is generally cheaper than iOS in some respects (more permissive runtime, dynamic loading available with caveats, no App Store review) and more expensive in others (heterogeneous device matrix, multiple OEM customisations, JNI complexity).

Total Android GA, building on iOS: **8-12 engineer-quarters**. Some of the iOS work is reusable (renderer architecture, capability codegen pattern, lifecycle scopes), reducing the marginal cost.

### Engineering cost — both platforms together

Plus shared cross-platform work: **3-5 engineer-quarters** for things that don't fit either platform alone (mobile-specific framework primitives, the build-system target flag, the mobile docs structure).

**Realistic Position C total: 26-39 engineer-quarters**, or **6.5-10 engineer-years**. Calendar time depends on team size:
- 2-engineer team: 13-20 calendar quarters, or **3.5-5 calendar years**.
- 3-engineer team: 9-13 calendar quarters, or **2.5-3.5 calendar years**.
- 4-engineer team: 7-10 calendar quarters, or **2-2.5 calendar years**.

In dollar terms: at $50k loaded cost per engineer-quarter, **$1.3M-$2M of engineering cost**, plus management, plus marketing, plus device-test labs, plus per-platform tooling (Apple Developer Program, Play Store registration, code-signing certificates, possibly CI infrastructure on macOS for iOS builds). Round number: **$2M-$3M to ship mobile GA**.

### How does this compare to comparable projects?

- **Flutter** spent its first 4-5 years (roughly 2014-2018) reaching mobile GA, with a Google-funded team that started at ~5 engineers and grew to 30+. Estimated 50-150 engineer-years for the GA mobile story alone (excluding desktop and web).
- **React Native** spent its first 3-4 years reaching mobile GA with a Meta-funded team of 15-30 engineers. Probably 60-120 engineer-years for mobile GA.
- **Tauri Mobile** has been alpha-flavored for 4 years with a small (1-3 engineer) volunteer team. Engineer-years are hard to count for OSS but probably 5-10 person-years equivalent, and they're not yet at GA.
- **Compose Multiplatform** reached iOS GA in 2024 after about 3 years of focused iOS work with a JetBrains team of 5-10 engineers. Probably 15-30 engineer-years.

Carbon-native's 6.5-10 engineer-year estimate for GA is *optimistic relative to all of these*. The optimism is justifiable because (a) we have the architectural foundation already (kernel, plugin model, capability system) and aren't building from scratch; (b) the desktop work has already shaken out many design decisions that mobile would otherwise have had to face; (c) we have the option to scope tightly (iOS first, Android later, no iPadOS-specific work, etc.). But "optimistic" is the right framing — the realistic case could easily be 50% higher than the estimate, which puts us at 10-15 engineer-years and pushes the calendar timeline out further.

## Other costs that are not engineering

### Hardware

- iOS test device matrix: at least one iPhone (current generation) plus one iPad plus one older device for compatibility testing. ~$3k.
- Android test device matrix: at least three Android devices spanning Pixel, Samsung, and one budget device, across two OS versions. ~$2k.
- Mac for iOS development (every developer building iOS work needs one): ~$2k/dev.
- Total hardware: $10k-$30k depending on team size.

### Subscriptions and certificates

- Apple Developer Program: $99/year per organization.
- Play Store one-time fee: $25.
- Code-signing certificates and HSM costs (already required for desktop, but mobile adds entitlements): ~$500/year incremental.
- App Store Connect API access: included in Apple Developer.
- CI infrastructure on macOS (required for iOS builds): GitHub Actions macOS runners are ~$0.08/minute; estimated $300-1000/month for a moderately active mobile project. Cheaper if self-hosted on a Mac mini.

Total: a few thousand dollars per year, immaterial relative to engineering cost.

### Marketing and documentation

- Mobile-track docs: covered above as engineer-quarter time, but also tech-writer time. Estimate: 0.5-1 tech-writer-quarter for v1 docs.
- Conference talks announcing mobile: travel, time. Maybe 0.1 engineer-quarter and a few thousand dollars.
- Demo apps for showcasing: at least one polished mobile demo app to put in the App Store / Play Store as proof-of-concept. Estimate: 0.5-1 engineer-quarter.

### Ongoing post-GA cost

GA is not the end. After GA, the mobile codebase has:

- Per-OS-release work. iOS 18, iOS 19, iOS 20 each have new APIs and deprecations. Maintaining compatibility is ~0.25-0.5 engineer-quarter per major iOS release. Android is similar.
- Plugin parity maintenance. New plugins need mobile ports. Estimate: an ongoing ~0.5-1 engineer-quarter per year of dedicated mobile-plugin engineering.
- Bug fixing on mobile-specific issues. Mobile bugs tend to be platform-specific and require platform-expert engineers. Estimate: ~10-25% of total team bandwidth post-GA goes to mobile-specific bugs.
- App Store review responses. Apple periodically rejects updates for new policy reasons; each rejection is a few engineer-days. Estimate: ~0.1-0.25 engineer-quarter per year.

Post-GA mobile maintenance: **~2-4 engineer-quarters per year, indefinitely**.

## Comparison: Position C cost vs. opportunity cost

The 26-39 engineer-quarter Position C estimate is large in absolute terms. It's also large relative to what else those engineer-quarters could buy:

- A complete subprocess plugin tier with sandbox-tier-2 enforcement: ~5-8 engineer-quarters.
- World-class enterprise features (MDM, SSO/OIDC for plugin registries, SBOM, SLSA L3): ~10-15 engineer-quarters.
- The web-render-only target: ~5-10 engineer-quarters (per `13-web-migration/`).
- Polishing the desktop dev loop to genuinely best-in-class (HMR, devtools, error UX, every editor integration): ~6-10 engineer-quarters.
- The first-party AI-tooling story (`14-ai-and-tooling/`): ~5-10 engineer-quarters.
- A genuinely curated v1 stdlib of high-quality plugins: ~10-15 engineer-quarters.

If carbon-native has 30 engineer-quarters of capacity over the next 2 years, the question is which of the above to fund. Mobile GA absorbs *all of it*. Picking mobile means deferring or skipping every other item. Picking against mobile means investing in two-to-three of the others.

This is the actual choice the scope question is forcing. Position C isn't "we add mobile to the roadmap"; it's "we pick mobile *instead of* most of the other v3+ ambitions."

## Risk-adjusted cost

The estimates above are point estimates. The realistic distribution is wider:

- **20% chance** the work goes ~25% faster than estimated. Lucky alignment of architecture, no surprise platform issues, capable team.
- **40% chance** the work matches the estimate.
- **30% chance** the work runs ~50% over estimate. One major architectural surprise (a renderer issue, an Apple review rejection, a plugin port that's harder than expected).
- **10% chance** the work runs 100%+ over estimate, or fails to ship. Multiple major surprises, team turnover, App Store rejection cascade.

Risk-adjusted Position C: **~30-40 engineer-quarters expected**, with a meaningful tail risk of **45-50+ engineer-quarters** if things go badly.

## What this means for the decision

The numbers above should make the user uncomfortable, *because they should be uncomfortable*. Position A is free. Position B is a few engineer-quarters. Position C is a multi-year, multi-million-dollar commitment that absorbs most of carbon-native's plausible v3 capacity.

The case for Position C is therefore not "let's also ship to mobile." It's "carbon-native's identity is *cross-platform framework* and we're committing the resources required to make that real." If that identity isn't worth committing to, Position C is the wrong call regardless of how interesting mobile is technically.

The case for Position B is "we don't know yet, and a few engineer-quarters of focused research is worth the option value." That's defensible if the team has the focus to *not* drift, and the leadership to call the kill decision honestly when the prototype either confirms or denies feasibility.

The case for Position A is "we know enough already; mobile is a different product, and committing to never frees us to be excellent at desktop." Cleanest position if the audience is desktop-shaped.

## Open sub-questions

1. **What's the team-size assumption for Position C?** The 26-39 engineer-quarter estimate assumes a team of senior engineers familiar with the codebase. A smaller team (1-2 engineers) takes longer and risks burning out; a larger team (5+) needs management overhead the project may not have. Right team size is its own decision.
2. **Where is the team hired from?** US-based senior engineers cost roughly twice what European or Eastern European engineers cost. The same engineering output costs $1.3M or $2.6M depending on geography. The labor market choice is a real budget driver.
3. **Is there sponsorship that changes the math?** Big-tech sponsorship (a JetBrains-equivalent funding the iOS port) would change cost dynamics. Customer-funded engineering (an enterprise paying for mobile in exchange for a feature commitment) similarly. None of this is on the horizon as of writing, but it's worth knowing the threshold at which sponsorship would meaningfully change the calculus.
4. **What's the per-quarter revenue carbon-native could generate to offset cost?** Not relevant for a pre-revenue project, but if the project plans to monetise (paid plugins, paid support, paid hosted services), the mobile audience size affects revenue projections that could pay for mobile work over time. This is a separate file's worth of analysis if it matters.
5. **What's the kill criterion in absolute calendar time, not just budget?** "If after 6 quarters of GA work we're not feature-complete on iOS, we stop." Without a calendar-based kill criterion, projects drift. Define it before starting if Position C is chosen.

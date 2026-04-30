# Prior art: what RN, Flutter, Tauri Mobile, and the rest got right and wrong

Every architectural decision carbon-native faces about mobile has been faced — and answered, in various ways — by other frameworks. This file is a tour through the answers. The point is not to copy any of them; each made its choices in a context different from ours, and most made at least one choice they later regretted. The point is to know what's been tried so that the carbon-native decision doesn't accidentally re-invent a known failure mode.

The frameworks covered: React Native, Flutter, Tauri Mobile, Compose Multiplatform (Kotlin/JetBrains), Slint, MAUI, NativeScript, Capacitor, Ionic. A couple of native-Swift / Kotlin Multiplatform notes where they're informative.

## React Native — mobile-first, paid for it for a decade

React Native (Meta, 2015–present) is the closest analogue to "what if we built a JS framework that targets native UI." Their architectural choices and the costs they paid are the most-cited prior art in any conversation about JS-driven cross-platform UIs.

**What they got right.** The bridge-then-JSI evolution. RN started with an asynchronous JSON-based bridge between JS and native (extremely high-overhead, the source of most of RN's performance problems for the first six years), then in 2020-onward migrated to JSI, where JS values are direct pointers to host objects and the boundary is synchronous. Carbon-native's approach is closer to JSI from day one — rquickjs already exposes host objects to JS via direct pointer wrapping, capability-checked at call sites. The lesson: JSI was the right answer; bridge-to-JSI migration was a multi-year tax. Don't start with a bridge.

The native-component model. RN renders to native UIKit and Android View, not to a custom canvas. Components like `<View>` and `<Text>` map to platform primitives. This buys consistent platform-native look (good) at the cost of platform divergence (different on iOS vs Android, debugging it requires understanding both sides). Carbon-native's choice — Skia-uniform rendering — is the *opposite* of RN's choice, and gets the opposite tradeoffs. The relevant lesson is that RN's choice was forced by their target audience (mobile devs who wanted "feels native"); ours is forced by our target audience (devs who want "renders the same everywhere").

**What they got wrong.** Mobile-first lock-in. RN was built assuming mobile constraints. The threading model (a JS thread, a native UI thread, a layout thread, a Yoga thread), the lifecycle hooks, the styling system (a CSS-flavoured subset, not the actual CSS), the asset pipeline — all designed for mobile. When RN tried to add web (Microsoft-backed `react-native-web`) and desktop (Microsoft's `react-native-windows`, Microsoft's `react-native-macos`), each effort has been a partial port that took years to mature and still feels second-class. Six years in, RN's web and desktop targets are credible but not *equal* to mobile. The lesson: starting on one platform locks you into that platform's assumptions, and second platforms are five-year projects to add credibly.

The Hermes JS engine. RN initially used JavaScriptCore on iOS (Apple-allowed) and Hermes on Android (their own, optimised for AOT bytecode). The engine fragmentation has been a source of subtle differences for a decade. Carbon-native using rquickjs everywhere avoids this fragmentation, but the lesson is: pick one engine and stick with it across all platforms, even if a per-platform engine would be 10% faster. Consistency is more valuable than per-platform optimisation.

The plugin (native-module) ecosystem. RN's native modules are written in Objective-C / Swift / Java / Kotlin. Each platform has its own plugin source. A library author writing a mature RN plugin has to maintain four codebases: iOS native, Android native, the JS-side TypeScript wrapper, and (now) the C++ side for JSI-aware modules. The result is a plugin ecosystem with high quality but slow growth, where most plugins lag behind RN versions because the maintainers can't keep up. The lesson: cross-platform plugin source is essential. Carbon-native plugins should be written once (in Rust) and work on every platform, even if mobile static-linking changes how they ship. Don't build a model where plugin authors maintain N codebases.

**Verdict for carbon-native.** Use RN as the inverse-architectural-precedent. Their choices are mostly good for their audience and bad for ours. The bridge-to-JSI migration is the cautionary tale: pick the right boundary shape from day one. The plugin source-fragmentation is the hardest lesson: once a library author has to maintain N codebases per platform, your plugin ecosystem permanently lags.

## Flutter — Skia, Dart, mobile-to-desktop, took ten years

Flutter (Google, 2017–present) is the architectural precedent closest to what carbon-native would be on mobile, in the sense that they use Skia for rendering, do not embed a webview, and have a non-DOM authoring language (Dart). Their answers to almost every question we'd face on mobile are answers worth knowing.

**What they got right.** The architectural commitment. Flutter committed to Skia rendering everywhere, no platform-native widgets, Dart as the only language, AOT-compiled to native code. Each commitment was controversial when made and has been validated repeatedly since. Pixel-identical rendering across Android, iOS, Windows, macOS, Linux, and embedded targets has proven more valuable than the "feels native" criticism predicted. The lesson: rendering uniformity is a stronger position than platform-fidelity, even on platforms where users expect platform-fidelity. Carbon-native's CPU-rasterized version of this bet is structurally similar.

The hot reload story. Flutter's hot reload is the gold standard. Edit a Dart file, see the change in under a second, with state preserved. The carbon-native equivalent (HMR via signal-graph preservation, in `05-build-pipeline/`) is targeting the same experience. Flutter proved hot reload is a primary developer-experience differentiator; we should aim for parity.

The ahead-of-time compilation. Dart is AOT-compiled to native code for production; this sidesteps Apple's no-JIT rule entirely. Carbon-native's QuickJS bytecode compilation (`qjsc -c`) is the equivalent strategy at a smaller scale. Both work. The lesson: AOT-compiling the user's code into the app bundle is the only sustainable answer to App Store JIT restrictions.

The renderer (Skia, then Impeller). Flutter started on Skia, which is what carbon-native would also use on mobile (likely via `tiny-skia` for desktop and the full `skia` for mobile, or possibly Skiko). They migrated to their own Impeller engine in 2022-2024 because Skia's pipeline-compilation latency was causing first-frame stutters on iOS. The lesson: Skia is the right starting point on mobile; the engine layer may need to grow into something more controlled later. We should not start by building Impeller-equivalent on day one, but we should accept that the rendering layer might need to diverge from upstream Skia eventually.

**What they got wrong.** Dart. The language itself is fine — clean syntax, good tooling, decent type system. But Dart is a Google language with a tiny ecosystem outside Flutter. Adopting Flutter means adopting Dart, which means giving up the JS/TS ecosystem. This has been Flutter's largest adoption barrier. Many teams that would have liked Flutter's other choices stayed with React Native for ecosystem reasons. The lesson: ecosystem matters more than language design quality. Carbon-native's choice to stay on JS/TS is correct and validated by Flutter's adoption pain.

The desktop story. Flutter's desktop targets (Windows, macOS, Linux) shipped years after mobile and still feel like mobile-shaped UIs running in a desktop window. Window menu integration, multi-window support, native scrolling behavior, native context menus — all of these have been ongoing pain points. The lesson: when you start with mobile, the desktop port inherits mobile assumptions and never quite shakes them. Carbon-native is doing the opposite: desktop first. The mobile port (if it happens) will inherit desktop assumptions and have the inverse problem. This is unavoidable; the question is whether you'd rather ship a great desktop framework that has a so-so mobile port, or a great mobile framework with a so-so desktop port. Flutter chose the second; carbon-native is on the first path.

The binary size. Flutter mobile apps are ~15-20 MB minimum, desktop apps closer to 25 MB. The Skia + Dart runtime + framework engine is large. This is fine on mobile (median app store size is 50+ MB) and acceptable on desktop. But it means Flutter cannot be the "tiny binary" framework — that niche is open, which is part of carbon-native's bet. The lesson: Flutter's binary size is the cost of Skia + AOT-Dart + the engine; carbon-native's smaller binary on desktop comes from CPU rasterization (no GPU pipeline) + tiny QuickJS + tighter compile settings. On mobile, those advantages narrow because GPU rasterization becomes more important and the runtime stack grows.

**Verdict for carbon-native.** Flutter is the precedent for "this kind of architecture works on mobile, but it costs a decade." The technical playbook (Skia, AOT, hot reload, uniform rendering) is well-validated. The cost (engineering, time, ecosystem dilution) is sobering. If carbon-native ever goes to mobile GA, we are walking a path Flutter walked, with one tenth the team and a head start of zero on mobile.

## Tauri Mobile — alpha-shaped, plugin-gap-killed

Tauri Mobile (2022–present) is the most architecturally similar to carbon-native — small Rust core, JS app code via webview rather than a custom renderer, capability-based security. The differences with carbon-native are real (they use the OS webview; we use Skia), but the project shape is closer than any other.

**What they got right.** The decision to do mobile at all was bold. Tauri's mobile work has produced a real codebase that real teams use. The capability system extending to mobile permissions (`Info.plist`, `AndroidManifest.xml` emission) is the right shape. The single-source-of-truth `tauri.conf.json` driving both desktop and mobile builds is the right shape. The decision to support the official iOS / Android tooling (`xcodebuild`, Gradle) rather than reinventing it is the right shape.

The plugin model adaptation. Tauri Mobile plugins are statically linked; the mobile build embeds the plugins at compile time rather than dynamically loading them. This is the only viable model on iOS and the team accepted it cleanly. The plugin ABI is essentially the same shape on both desktop and mobile, with the difference being only in distribution. Carbon-native's keep-doors-open Rule 4 follows from this Tauri Mobile lesson.

**What they got wrong (or paid for).** The plugin gap. Tauri Mobile inherited Tauri Desktop's plugin ecosystem, but most desktop plugins were not designed to be statically linked — they assumed dynamic loading, OS-native paths, subprocess spawning for OAuth flows, and a dozen other desktop-shaped behaviors. The mobile port of any given plugin is its own project, and most plugin authors haven't done it. Result: a Tauri Mobile project hits "the plugin I need doesn't exist for mobile yet" early and often. Teams pivot to Flutter or React Native at that point. The lesson: GA mobile without plugin-set parity is GA mobile with a usability cliff. Carbon-native cannot ship mobile GA without committing to bringing the plugin set with it.

The webview-on-mobile choice. Tauri uses WKWebView on iOS and the Android System WebView on Android. This is fine for many app shapes but inherits all of webview's mobile pain: keyboard avoidance, scroll inertia, full-bleed layout, status bar handling, deep linking. Each is a problem Tauri has had to solve at the framework level. Carbon-native using Skia would not have these problems but would have *different* problems (touch handling, gesture recognition, accessibility integration with VoiceOver and TalkBack). The lesson: webview on mobile inherits a different bag of problems than Skia on mobile. We should not assume Tauri's mobile pain points translate to ours.

The multi-year alpha. Tauri Mobile shipped as alpha in 2022 and was still being called alpha as of 2026. The "alpha" status is a real signal — there are real bugs, real platform gaps, real plugin holes — and it has been a marketing pain. Some users hear "alpha" and stay away; some users hear "Tauri" and assume mobile is shipped. The communications gap is large. The lesson: a long alpha period without a clear graduation criterion is messy. Either commit to GA with a date, or stay in research-prototype mode with explicit "do not depend on this for production" framing. Don't drift in between.

**Verdict for carbon-native.** Tauri Mobile is the precedent that maps most directly to "small Rust desktop framework expanding to mobile." Their pain points — plugin gap, alpha drift, communications muddle — are exactly the pain points carbon-native would face on the same trajectory. The team that wants Position B in `scope-question.md` should look at Tauri Mobile for the failure modes; the team that wants Position C should look at Tauri Mobile for the cost of not committing harder.

## Compose Multiplatform — Kotlin, Skia via Skiko, the closest architectural sibling

Compose Multiplatform (JetBrains, 2021–present) is what you'd get if Google had funded a "Flutter but Kotlin" project. Kotlin source. Skia rendering on every platform via Skiko (a Kotlin/Java binding to Skia). Targets Android, iOS, desktop (Windows, macOS, Linux), and web. Their mobile story reached GA in 2024-ish.

**What they got right.** The architectural commitment to Skia everywhere, with platform-specific UI extensions where needed. The Compose model itself — declarative, reactive, similar in shape to Solid or React. The decision to rely on `Skiko` (a wrapper around real Skia) rather than reimplementing the rendering pipeline. The acceptance that the iOS port would need to grow into UIKit interop for things like text input and scroll inertia (the "native compositor coexistence" mode that v3.2 of carbon-ideas's long roadmap proposes for carbon-native).

The plugin model. Compose plugins (libraries) are written once in Kotlin and compile to all platforms; the cross-compilation is handled by Kotlin Multiplatform Mobile (KMM). Carbon-native's analogue would be plugins written once in Rust and compiled to all platforms, which is structurally the same shape. KMM proves it works.

**What they got wrong.** The iOS-specific compositor pain. Compose Multiplatform on iOS has run into UIKit interop issues — text input with native keyboard, accessibility through VoiceOver, system-level features like Live Text — that required bridging Skia surfaces to UIKit views. The result is a "hybrid surface" model where some parts are Skia-rendered and others are UIKit-rendered. This is the v3.2 idea in carbon-ideas's long-roadmap, and it's a known architectural compromise. The lesson: pure Skia rendering on iOS is insufficient for a polished app; you need at least some UIKit interop, which means the renderer needs to know about hosting platform views.

The audience. Compose Multiplatform's target audience is Kotlin developers, which is a smaller pool than JS developers. JetBrains' funding has kept the project alive, but adoption has been slower than Flutter or React Native. The lesson, again, is that ecosystem matters: even with great engineering, a smaller language pool is a smaller adoption ceiling.

**Verdict for carbon-native.** Compose Multiplatform is the closest architectural sibling. Their Skia-on-iOS path is what carbon-native would walk. Their UIKit-interop pain is what carbon-native would inherit. Their plugin model (write once in Kotlin, compile to all platforms) is what carbon-native should aim for (write once in Rust, compile to all platforms). If we go GA mobile, Compose Multiplatform is the team to call for advice.

## Slint — small, embedded-first, mobile-as-side-quest

Slint (formerly SixtyFPS, 2020–present) is a Rust-based GUI framework with desktop and embedded targets and *experimental* mobile support. Their binary size is the closest carbon-native has to a same-niche peer (Slint binaries can be under 1 MB, ours target 1.5 MB).

**What they got right.** The small-binary discipline. Slint has shown that 1 MB GUI binaries are feasible. They use a custom DSL for UI and Rust for everything else. Their renderer can be CPU or GPU; CPU mode is competitive on simple UIs.

**What they got wrong (for our purposes).** Their authoring language. Slint uses a custom declarative DSL, which is great for embedded but a hard sell to JS developers. Carbon-native's JS/TS target audience would not pick Slint. The lesson is just that Slint serves a different audience — embedded systems, kiosks, instrument panels — and their mobile story is a side quest, not a focus.

The mobile work itself. Slint has experimental mobile support that has been "experimental" for years. The team is small; the mobile work is not their focus. The result is a code path that exists, occasionally works, and is not anybody's primary surface. The lesson is the same as the Tauri Mobile lesson: hedged commitments to mobile drift into perpetual experimental mode.

**Verdict for carbon-native.** Slint validates the "tiny GUI binary" niche carbon-native targets. Their mobile experience is a cautionary tale about hedged commitments. We should follow them on size discipline and *not* follow them on mobile-as-side-quest.

## MAUI — Microsoft, cross-platform, anemic adoption

MAUI (Microsoft, 2022–present) is the successor to Xamarin, targeting Windows, macOS, iOS, Android, and Tizen with C# / .NET. Microsoft committed to GA cross-platform from day one; the technology works; adoption has been weaker than Flutter or React Native.

**What they got right.** The build system handles all five platforms from one C# codebase. The plugin / library ecosystem inherits from .NET, which is enormous. The capability mapping handles iOS entitlements and Android permissions automatically. Microsoft funded it.

**What they got wrong.** Mindshare. Despite being technically capable and Microsoft-backed, MAUI hasn't displaced Flutter or React Native in cross-platform development. Some of this is C# vs JavaScript audience size; some is Microsoft's spotty history with cross-platform UI (Xamarin, UWP, WinUI, MAUI is the fourth attempt); some is just that "category-defining" matters more than "capable." The lesson: even with funding and engineering quality, a category that's already defined by Flutter and React Native is hard to break into without a strong differentiator.

The platform-native widget choice. MAUI uses native widgets per platform (like RN), so it inherits the same divergence and the same per-platform debugging pain. Carbon-native's Skia-uniform choice avoids this; whether that translates to user adoption is the open question.

**Verdict for carbon-native.** MAUI is the cautionary precedent for "well-funded GA mobile cross-platform framework that didn't take off." The lesson is that engineering quality alone doesn't guarantee adoption; differentiation does. Carbon-native's differentiators (1.5 MB on desktop, capability codegen, JS without V8) are sharper than MAUI's, but they're sharper *for desktop*. Translating them to mobile is where the differentiation has to either survive or be replaced by something else.

## NativeScript — mobile-first JS, second-place finish

NativeScript (Telerik / Progress, 2014–present) is "what if JavaScript could write native iOS and Android apps" without the React-style declarative layer (it added one later via Angular and Vue integrations). Mobile-first; never reached the audience of React Native.

**What they got right.** Direct JS-to-native bridging without an intermediate framework. Real native widgets. Decent plugin ecosystem.

**What they got wrong.** Adoption. NativeScript is technically competent but reached maybe 5–10% of React Native's usage. The lesson is the standard one: in cross-platform JS framework category, the second-place finisher is much smaller than the first.

**Verdict for carbon-native.** NativeScript is the precedent for "JS-to-native cross-platform framework that wasn't React Native and never will be." If we enter the same category, we'd be entering it with worse name recognition than NativeScript had. This is the second-place-is-tiny lesson: if we're going to be cross-platform JS, we need a differentiator that React Native doesn't have. Skia-uniform rendering is one; capability codegen is another. Whether those are enough is the bet.

## Capacitor / Ionic — webview-based, established, niche-specific

Capacitor (Ionic, 2018–present) is "Tauri for hybrid mobile apps before Tauri Mobile existed." Webview-based, native plugin bridge, targets iOS / Android. The Ionic UI framework on top of Capacitor is one of the longest-lived hybrid-mobile stacks.

**What they got right.** Pragmatism. Capacitor accepted that hybrid mobile means webview, and built the best webview-based mobile framework anyone's built. The plugin model (Capacitor Plugins) is solid. The deployment story is solid. They serve a clear audience: web developers who want to ship a mobile app and don't care about native-feeling UI.

**What they got wrong (relative to carbon-native).** The webview choice carries all of webview's mobile costs. They're a different product, not a cautionary tale.

**Verdict for carbon-native.** Capacitor / Ionic is the precedent for "webview-based mobile framework done well." If we ever need to articulate why we're not webview-based on mobile (we wouldn't be — we'd be Skia-based), Capacitor is the comparison: same audience as Tauri but specifically focused on mobile, decent execution, known ceiling.

## Kotlin Multiplatform / Swift Multiplatform — share logic, not UI

Kotlin Multiplatform Mobile (JetBrains) and the slowly-emerging Swift cross-platform story are the "share business logic, write UI per platform" approach. They are the architectural opposite of Flutter / RN / carbon-native: don't try to share the UI layer; share the data layer, the business logic, the networking, and let each platform have its own native UI.

**What they got right.** The recognition that UI is the hardest thing to share well, and the framework cost of trying is enormous. KMM teams ship apps faster than RN teams in some cases because they're not fighting the framework.

**What they got wrong (for our purposes).** They're not solving our problem. Carbon-native's pitch is "write the UI once and ship it everywhere." KMM's pitch is "write the UI three times, share everything else." Different products.

**Verdict for carbon-native.** KMM is the architectural foil. Every "but couldn't we just share less" argument leads here. We've already decided we want to share UI, which forecloses KMM's approach. The lesson is mostly that *not all teams want what we're offering*, and the KMM users are the ones who'd never use carbon-native anyway.

## Cross-cutting lessons

Pulling the threads together, the patterns that emerge across the prior art:

**Lesson 1: starting platform shapes the framework.** Flutter, RN, NativeScript started mobile and inherited mobile assumptions; their desktop targets are second-class. Slint, Iced, Druid started desktop and have not made successful mobile transitions. Compose Multiplatform started ambidextrous (Kotlin had Android first, then desktop, then iOS) and the result is the most balanced of any of them. Carbon-native is desktop-first; if mobile happens, it will inherit desktop assumptions.

**Lesson 2: plugin ecosystem parity is non-negotiable for GA.** Tauri Mobile, Compose, RN — all of them face plugin-gap pain. Mobile users who can't get the plugin they need pivot. The decision to go GA mobile is implicitly the decision to either bring the entire plugin set with you or accept that mobile users will hit a wall.

**Lesson 3: alpha-forever is a real failure mode.** Tauri Mobile, Slint mobile, RN web, Flutter desktop — many frameworks have an "experimental" / "alpha" tier that drifts for years without graduating. The communication cost is real: some users assume it's shipped, some users avoid it because it's experimental, neither group is happy. Either commit to a graduation date or commit to permanent research-prototype framing.

**Lesson 4: ecosystem language matters more than language design.** Dart is a fine language; Kotlin is a fine language; C# is a fine language. None of them have JS's ecosystem. Frameworks that bet against JS lose adoption every time. Carbon-native's JS/TS choice is the correct bet by every comparable precedent.

**Lesson 5: rendering architecture is downstream of audience.** RN's native-widget choice serves devs who want platform-native fidelity. Flutter's Skia-uniform choice serves devs who want pixel-identical rendering. Both are correct for their audience. Carbon-native's Skia-uniform-on-CPU choice serves devs who want desktop-style consistency without GPU dependency. The audience for that is real; whether it's large is the open question.

**Lesson 6: cross-platform code reuse is real but not free.** Even Flutter, the gold standard, has per-platform engineering costs. Things like text input, accessibility, deep linking, lifecycle, and platform integrations require per-platform work. The "write once, ship everywhere" promise is more like "write 80% once, write 20% per platform, plus per-platform integration testing." Carbon-native should plan for the same shape if it goes mobile.

## What this means for the carbon-native decision

If carbon-native commits to mobile (Position C), we are walking a path that has been walked by Flutter (mostly successfully, in a decade with Google funding), Compose Multiplatform (successfully, in five years with JetBrains funding), Tauri Mobile (still walking, four years in), MAUI (successfully but with anemic adoption), and several others. The path is well-marked. The cost is well-known. The success rate, weighted by team size and funding relative to ambition, is mixed.

If carbon-native commits to never (Position A), we are joining Iced, Druid, egui, Slint-as-it-actually-is. Smaller audience. Cleaner identity. Well-validated as a niche.

If carbon-native commits to research-only (Position B), we are walking the Tauri-Mobile-pre-2022 path. The risk is drifting into Tauri-Mobile-post-2022; the discipline required is significant.

None of the precedents fits carbon-native exactly. The closest analogue is probably **a hypothetical Compose Multiplatform built by a smaller team with less funding**. That sentence should make the user uncomfortable in proportion to whichever position they're leaning toward.

## Open sub-questions

1. **Which of the precedents above maps most usefully to carbon-native's actual constraints?** Different stakeholders will see different ones as primary. Settling this affects how we communicate the mobile decision externally.
2. **Is there a precedent we're missing?** Game engines (Unity, Unreal) ship to mobile from desktop-first roots and might be informative, though the audience is different. Frameworks like Bun or Deno that ship runtimes to mobile (Bun has experimental iOS work) could be relevant. Worth a separate scan if we go down this road.
3. **How do we keep this file current?** Tauri Mobile shipping GA in 2027 would be a major data point. Compose Multiplatform shipping a major-version-2 architectural change would change our reading. This file should be revisited at least annually if mobile remains an open question.
4. **Should we talk to any of these teams?** The Tauri team and the Compose Multiplatform team would both probably be willing to share lessons informally. Formalising that into an "advisory" relationship is a separate question, but at minimum, having read their public retrospectives is valuable input to the scope question.
5. **What does each precedent's failure mode look like in carbon-native's specific case?** The above is general; turning it into "if carbon-native makes Tauri Mobile's exact mistakes, here's what year three looks like" would sharpen the warning. Worth doing if Position B or C is being seriously considered.

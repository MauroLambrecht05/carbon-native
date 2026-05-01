# 12 — Mobile migration

This is a **decision epic**, not a build epic. There is no work in this folder that anybody is committed to doing. The folder exists so that a single question can be answered properly, with the alternatives laid out, the costs named, and the consequences for the rest of the roadmap traced. The question is:

**Do we ship carbon-native to iOS and Android? When? In what shape? Or never?**

The default position, per `00-the-frame/what-we-are-not.md`, is "carbon-native is desktop-only by design until otherwise." That default isn't a quiet preference; it's a load-bearing piece of the v1 product story. Mobile is not on the v1 critical path. Mobile is not in v1 marketing. Mobile is a question we are deliberately keeping open while we ship the desktop product, because every framework that has tried to be a desktop framework *and* a mobile framework simultaneously has paid for that ambition in years.

This folder exists to make the "yes," "no," "maybe later," and "never" answers all available — with the cost of each — and to make sure that whichever way we go, v1 doesn't accidentally lock us out of the choice we eventually want to make.

## Why this is its own epic and why it's a decision epic

Mobile is not a small follow-on. Mobile is a separate product. The architectural assumptions desktop carbon-native makes — dynamic plugin loading via `dlopen`/`LoadLibraryExW`, single-process trust model, system-browser fallback for OAuth, file-system-shaped storage, `tao` windowing, multi-window-as-default, JIT-compiled or AOT-compiled JS bytecode running in QuickJS, Rust crates linked statically into a single binary the OS will run as a normal user-space process — every one of those assumptions is wrong on at least one mobile platform. iOS forbids dynamic library loading from outside the signed app bundle. iOS forbids JIT in apps not granted entitlements. Android's process model is `Activity`-shaped, not "spawn a new process." Both platforms have a permission-prompting model orthogonal to capability codegen. Both platforms have lifecycle states (`applicationDidEnterBackground`, `onPause`) that desktop carbon-native does not handle, because desktop apps don't get backgrounded the way mobile apps do.

A mobile carbon-native would therefore be a partial rewrite of the runtime, the plugin loader, the build pipeline, the capability mapping, and the framework's lifecycle scopes. The DSL stays. Char stays. tiny-skia mostly stays. Almost everything else changes shape.

Because the work is large, the costs are real, and the marketing implications cascade across every other epic, the decision deserves its own folder rather than being one bullet inside `00-the-frame/`.

## How this epic relates to the five load-bearing bets

Mobile breaks several bets simultaneously, which is why it deserves its own epic rather than a parenthetical mention in another one.

**Bet 1 (the 1.5 MB binary).** The desktop kernel target is 1.5 MB. A mobile build adds Skia GPU backends per platform (Metal on iOS, Vulkan/GLES on Android) — each is 2–4 MB. It adds platform-shape glue (UIKit bindings, Activity lifecycle, JNI shim). It probably adds AOT'd JS bytecode at a different shape than desktop's `qjsc -c`. The "1.5 MB" line is a *desktop kernel* line. Mobile apps are larger by their nature; the iOS App Store's median app is around 50 MB. The 1.5 MB story isn't false on mobile so much as it doesn't apply: nobody downloads an iOS app and is surprised it's bigger than a webpage. The marketing line "the smallest credible desktop framework" doesn't carry over to "the smallest credible mobile framework" because the comparison set is different (Flutter, React Native, native Swift/Kotlin), and a 5 MB Flutter app is already considered small.

**Bet 2 (CPU rasterization is fast enough).** This bet rests on tiny-skia's CPU raster being fine for desktop UI workloads. On mobile, two things change. First, the screens are physically smaller but pixel-denser — a 6.7" iPhone screen at 460 ppi has fewer pixels than a 4K monitor, so the raw fill-rate budget is smaller, which helps. Second, mobile devices are battery-bound; a CPU rasterizer continually waking the cores costs more battery than a GPU rasterizer that lets the CPU sleep. Damage tracking helps a lot here, but the bet shape changes: on desktop, "CPU is fast enough"; on mobile, "CPU is fast enough *and* battery-efficient enough." Possibly true. Possibly not. It would have to be measured on real devices, which we cannot do without doing the port.

**Bet 3 (QuickJS is fast enough).** QuickJS works fine on iOS (it's a portable C library, no JIT, no system dependencies). The complication is App Store review: Apple historically allows apps to embed JS engines for app-internal scripting, but disallows downloading and running new JS code at runtime in ways that look like an app store within an app store. QuickJS running pre-compiled bytecode shipped inside the IPA bundle is fine; QuickJS dynamically downloading and executing new bytecode from a server is the line that kills review. Carbon-native's auto-updater story would have to change shape on mobile (no in-app code updates; only TestFlight/App Store builds).

**Bet 4 (capability codegen is the differentiator).** This bet survives mobile, but it changes shape too. On desktop, the capability lockfile is the artifact; the OS has no opinion. On mobile, capabilities have to map to the platform's permission system: `Info.plist` keys on iOS (`NSCameraUsageDescription`, `NSLocationWhenInUseUsageDescription`), `<uses-permission>` declarations in `AndroidManifest.xml`, runtime permission prompts on Android 6+. The capability codegen pipeline has to emit these. That's actually a nice forcing function — it makes capability codegen *more* valuable on mobile, because the mapping from "the code says `@needs camera`" to "the manifest says `NSCameraUsageDescription`" is exactly the kind of thing developers get wrong at submission time. But the codegen has to learn the mapping, and the mapping is platform-specific.

**Bet 5 (the plugin C-ABI stays stable).** This bet outright breaks on iOS. iOS forbids loading arbitrary dynamic libraries that aren't part of the signed app bundle. The whole "drop a `.dylib` next to the app and it gets loaded at runtime" model is illegal. On mobile, plugins must be statically linked at build time; `carbon plugin add` becomes "modify the project's plugin list and rebuild." The C-ABI itself can stay the same (in-process function calls), but the *distribution* model — third parties shipping signed plugin binaries that download into installed apps — is gone. This is fine if we accept "mobile is a different distribution model"; it's a problem if we promised plugin authors "you write one plugin, it works on every platform."

Five bets. Three of them survive mobile with shape changes. Two of them (1 and 5) require us to either accept that mobile is a different product with different promises, or weaken the desktop promises to match the mobile reality, or simply not ship to mobile.

That's why this is a question, not a feature.

## What this epic covers

This folder lays out the decision in detail. It does not pre-decide. The files are:

- **`scope-question.md`** — the central CHOICE. Three positions: never, prototype-only, GA. Each position's cost, what it commits us to, what it locks us out of.
- **`keep-doors-open-rules.md`** — the constraints that v1 must respect *even if we never ship mobile*, so that "we changed our mind" is feasible later. JS↔Rust boundary serializable. No `repr(Rust)` types crossing FFI. FrameClock abstraction not Win32-bound. Plugin model treats static linking as one strategy among several.
- **`prior-art-rn-flutter-tauri-mobile.md`** — what every comparable project has done, and what each got right and wrong. RN spent five-plus years on mobile before the desktop and web stories caught up. Flutter's mobile-first design is why their desktop story still feels like a port. Tauri Mobile is alpha-ish and the plugin gap is killing teams that try to use it. Compose Multiplatform's Skia-on-iOS-via-Skiko is the closest architectural precedent we have. Slint, MAUI, NativeScript each teach a different lesson.
- **`cost-and-timeline.md`** — what shipping mobile would actually cost, in calendar quarters and engineer-quarters, drawn from comparable projects. Numbers that should make the user uncomfortable, because they should be uncomfortable. Mobile is not a six-week project under any honest accounting.
- **`if-we-ship-it.md`** — the architectural shape *if* the answer eventually is "yes." iOS first (BSD-flavour Unix similar to macOS, smaller test matrix, Skia is already validated there via Flutter). Android secondary. JS engine choice (rquickjs works on iOS today). Per-app static-linked binary vs runtime-host-app shape (the Lynx model). Capability mapping per platform.

## Files in this epic

```
12-mobile-migration/
├── README.md                           # this file
├── scope-question.md                   # CHOICE — the centerpiece
├── keep-doors-open-rules.md            # v1 constraints regardless of decision
├── prior-art-rn-flutter-tauri-mobile.md # what others did
├── cost-and-timeline.md                # what it would actually cost
└── if-we-ship-it.md                    # architecture if the answer is yes
```

## What this epic does NOT cover

- **The web target.** That's `13-web-migration/`. The two are sometimes lumped together because they share "we'd be porting carbon-native to a non-desktop runtime," but the technical and product shapes are different enough to warrant separate decisions. Web is a *render-only* target most likely; mobile would have to be full-product.
- **Cross-compilation tooling.** The Zig-cc-as-cross-compiler decision lives in `09-distribution-and-updater/cross-compilation.md`. That's a desktop-cross-compilation question (build for Linux from a Windows host); it doesn't have anything to do with mobile.
- **WASM plugins.** A mobile plugin model would probably lean heavily on WASM plugins (since dynamic loading is forbidden on iOS). The WASM plugin tier is itself a separate question in `03-plugin-system/sandboxing-tiers.md`. The mobile decision touches it but doesn't own it.
- **Platform-specific UX (touch gestures, safe-area insets, orientation handling, native navigation idioms).** If we ever ship mobile, those become real concerns; for the decision epic, we treat them as known unknowns rather than designing them in detail.

## Reading order

If you've never thought about this question, read in order: `scope-question.md` (the choice itself), then `prior-art-rn-flutter-tauri-mobile.md` (so you can calibrate against what others have done), then `cost-and-timeline.md` (so the numbers are concrete), then `if-we-ship-it.md` (so you know what "yes" looks like architecturally). Read `keep-doors-open-rules.md` last; it's the smallest and most actionable file, and it's the only one whose conclusions affect v1 work directly regardless of what you decide.

If you've already absorbed the question and are leaning one direction, read `keep-doors-open-rules.md` first — it's the one file that has consequences in the next sprint, and the choice you're leaning toward should inform how strict those rules need to be.

## Status snapshot

Today: nothing carbon-native ships works on iOS or Android. The kernel hasn't been compiled for ARM64-iOS or ARM64-Android. The plugin loader assumes `dlopen`-style dynamic loading. The capability system has no `Info.plist` emitter or `AndroidManifest.xml` emitter. The build pipeline has no `--target ios` or `--target android` flags. There is no touch-event routing in the input pipeline. There is no app-lifecycle scope in Char. The framework layer doesn't know about safe-area insets, orientation changes, or background suspension.

This is the right state for a project that hasn't decided whether to do mobile yet. None of the missing pieces is a regression; they're absences with intent. If the decision lands as "never," they stay absences forever. If the decision lands as "prototype-only," a research-grade subset gets built. If the decision lands as "GA," the missing list becomes a multi-quarter epic.

The cost of *not deciding* is small but real: every architectural decision in v1 either keeps the mobile door open or shuts it. `keep-doors-open-rules.md` is the cheapest, most boring file in this folder and the most useful regardless of which way the decision goes — because it costs almost nothing to follow those rules in v1, and unfollowed rules are expensive to reverse.

## What v1.0 success looks like for this epic

The epic ships when you have answered the scope question — picked one of the three positions in `scope-question.md` — and we have written the consequences across the other epics that depend on the answer. That's it. There is no "build" deliverable here. Choosing "never" is a successful outcome. Choosing "prototype-only" is a successful outcome that adds a v2 sub-epic. Choosing "GA" is a successful outcome that adds several quarters of work to v3.

The wrong outcome is leaving the question open indefinitely while v1 architectural decisions silently foreclose options. That's the failure mode this folder exists to prevent.

## Open sub-questions

These wait until the scope question is answered, but they're worth flagging so the answer is informed by what it implies:

1. **If we go GA: do we ship our own runtime app (the "Lynx" model — one host app on the App Store that runs many carbon apps as updateable bundles) or per-app binaries (each carbon app is its own App Store submission)?** The first sidesteps Apple's no-runtime-code-update rule via TestFlight-internal bundles; the second is the orthodox model. Each has tradeoffs in distribution friction, review surface, and per-app footprint.
2. **If we go prototype-only: who funds it?** "Research-grade prototype" sounds free but is a quarter of engineering time. The decision is meaningful only if there's a budget assigned. Otherwise "prototype" is a euphemism for "delayed forever."
3. **Does going to iOS imply going to iPadOS in the same effort?** They're the same OS now, but the layout idioms are different (touch vs cursor, multi-window vs single-window, sidebar vs tab bar). Treating iPad as "iOS unscaled" is what most React Native apps do badly; doing it well doubles the layout work.
4. **Where does macOS Catalyst fit?** It lets iOS apps run on macOS with minor changes. Does that mean a mobile build automatically becomes a second macOS target alongside the desktop one? Or does the desktop macOS target stay primary and Catalyst is irrelevant?
5. **What's the answer when an enterprise customer asks "do you support iOS"?** Today the honest answer is "no, and we don't plan to." If the answer becomes "yes, in 2027" or "no, ever" or "we have a research prototype," the sales script changes. Decide the script before sales asks.

These are downstream of the scope question. They exist to be answered after, not before.

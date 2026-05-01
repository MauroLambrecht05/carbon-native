# If we ship mobile, what does it look like?

This file is the architectural shape of a hypothetical mobile target. It does NOT commit to shipping mobile; that decision lives in `scope-question.md`. This file says: *if* the answer to that question is "B (prototype-only) or C (GA)," here's what we'd actually be building. Useful for cost-and-timeline estimation, useful for surfacing the architectural decisions that we'd then have to actually make.

It's also useful as a forcing function for `keep-doors-open-rules.md` — if we know in shape what shipping mobile looks like, we can keep v1 desktop work from accidentally foreclosing it. Reading this file should make it clearer what *not* to do in v1, even if we never ship the result.

## Platform priorities, in order

If we ship mobile, **iOS comes first.** Reasons:

- iOS is BSD-flavour Unix at the syscall level. Most Rust crates work without Android-specific patches.
- The iOS toolchain (Xcode, code signing, App Store) is well-documented and stable. Apple changes things, but they don't change daily.
- iOS users are higher-revenue per developer hour than Android users on average for the kinds of apps carbon-native targets (dev tools, productivity, niche desktop ports).
- The Apple Silicon shift means iOS and macOS share more architecture than ever — code that works on macOS aarch64 mostly works on iOS aarch64.

**Android second**, with a substantial gap. Android adds: a different syscall surface (Bionic libc, lots of subtle differences from glibc), a different graphics stack (Vulkan + AGSL + SurfaceView), a different distribution story (Play Store + sideloading + alternative stores), a different threading model (the Android main thread has restrictions different from iOS's), and a different lifecycle (apps are aggressively suspended in ways desktop apps aren't).

Shipping Android-first is not viable. Shipping Android-only is not viable. Shipping iOS-only is plausible as a "we want the desktop story extended one screen size down" story; that's where prototype-only or limited-GA could land.

## The JS engine question on mobile

QuickJS works on iOS and Android — it's portable C with no platform assumptions. rquickjs works on top.

But there's a complication on iOS: **JIT is forbidden.** Apple's app-review rules disallow JIT compilation in apps not signed with com.apple.developer.kernel.increased-memory-limit and the WebKit JIT entitlement, which Apple does not grant to general apps. Practical effect: V8, JavaScriptCore (in JIT mode), and other JIT-based engines can't be used. QuickJS is an interpreter; it has no JIT; it's compliant.

This is actually a small advantage for carbon-native on iOS — competing frameworks that bundle V8 (Electron-derivatives) literally cannot ship to the App Store without contortion. We can.

On Android, JIT is allowed; either QuickJS (interpreter) or a JIT-engine works. Sticking with QuickJS for consistency keeps the framework's binary footprint small.

## Renderer story on mobile

The desktop renderer is `softbuffer` + tiny-skia: a CPU pixmap presented through the OS compositor. On iOS, the equivalent is a `CAMetalLayer` or `CALayer`-backed surface; on Android, a `SurfaceView` or `TextureView`.

Two paths:

**A. CPU rasterization with platform present.** Rasterize via tiny-skia into a buffer, hand the buffer to UIKit / AppKit-equivalent / SurfaceView. Same code as desktop. Battery cost: higher than GPU-rendered alternatives because everything is CPU. Frame rate: probably enough for typical UIs but might struggle on 120 Hz iPhone displays for animation-heavy scenes. Implementation cost: lowest — most of the kernel just works.

**B. GPU rasterization via wgpu (Metal on iOS, Vulkan on Android).** Move the renderer to wgpu, which has Metal and Vulkan backends. Pull `carbon-canvas`-equivalent paths into the kernel for mobile. Battery cost: lower for animation-heavy work; equivalent for static UIs. Frame rate: solid 120 Hz. Implementation cost: substantial — this is essentially "ship a different renderer for mobile."

The honest answer: **start with A; offer B as opt-in for apps that need it.** Most apps don't. Apps that do (games, animation-heavy creative tools) opt in. This keeps the simple case simple and the complex case possible.

## Plugin model on mobile

The desktop plugin model is dlopen / LoadLibrary at runtime. **iOS forbids dlopen of arbitrary code at runtime** (App Store rule; technically possible with some entitlements but those are not granted to general apps).

So mobile plugins must be **statically linked at build time**. The architecture: plugins remain separate Cargo crates; plugin authors build plugins as static libraries; the carbon mobile build links them all into a single binary at compile time. The capability system, the manifest, the lifecycle hooks — all the same. The only difference is the loading mechanism.

This is consistent with the "design v1 desktop plugin loading so static-link is also a build mode" rule in `keep-doors-open-rules.md`. Plugins are independent of how they're physically loaded; the dispatch shape is the same in either case.

For Android, dlopen is allowed; we *could* use dynamic loading. But for code-sharing and consistency, statically-linked plugins probably make sense on Android too — the size cost is small (you only link the plugins your app declares) and the consistency win is real.

## Capability model on mobile

Most desktop capability kinds map straightforwardly to mobile equivalents:

- `fs.read` / `fs.write`: mobile sandbox-scoped to the app's container directory. iOS: `NSDocumentDirectory`-equivalent. Android: app-specific storage. Cross-app file access requires explicit user picker (which is a separate capability).
- `clipboard.read` / `clipboard.write`: same shape on mobile, but iOS has a privacy banner that fires when an app reads the clipboard. Apps must declare; users see the banner.
- `net.http`: same. Capability scope (URL allow-list) maps directly.
- `notifications.post`: completely different platform APIs but the same capability shape. Mobile notifications need an extra "user has permission" check that's separate from the app's declaration.
- `os.info`: more limited on mobile (privacy regulations restrict what's exposed).

Some capabilities don't make sense on mobile:

- `shell.spawn`: there's no shell on iOS or Android in the desktop sense. App-to-app launching via URL schemes or intents is a separate capability shape.
- `tray`: no system tray on mobile.
- `menu` (top-of-screen menu bar): no equivalent.

Some capabilities are mobile-only:

- `mobile.camera`, `mobile.microphone`, `mobile.location`, `mobile.contacts`, `mobile.health`. Each is a privacy-sensitive capability with platform-specific permission UI.

The capability schema needs `platforms = ["mobile"]` / `platforms = ["desktop"]` markers. Apps that use mobile-only capabilities don't run on desktop and vice versa, which is fine — the schema validates this at build time.

## Distribution and updater on mobile

This is the part where mobile breaks the most desktop assumptions.

**App stores own distribution.** iOS apps go through the App Store. Android apps go through Play Store, F-Droid, or sideloading. We don't ship installers; we ship app bundles that the store handles.

**App stores own updates.** The carbon-native updater (`09-distribution-and-updater/updater-protocol.md`) is irrelevant on mobile. The store's update mechanism is what users experience. We don't ship `latest.json`; we ship store builds.

**App stores own signing.** iOS: Apple-signed via App Store Connect. Android: developer-signed for Play Store, with Play App Signing as Google's intermediary. The carbon `signer` verbs (`01-cli/signer-and-publish.md`) are largely bypassed on mobile.

What the carbon CLI does for mobile builds:

- `carbon mobile build --target ios` produces an Xcode project that opens in Xcode and submits via the developer's standard workflow.
- `carbon mobile build --target android` produces an Android Studio / Gradle project that does the same.

We don't try to be the build orchestrator for store submission. We produce a project the developer can hand to Apple's or Google's tools.

## Lifecycle differences

Mobile apps have aggressive lifecycle. iOS suspends apps in the background; Android does the same and may kill them at any time. Carbon's reactive system, signal store, and plugin lifecycle need to handle this:

- **`onSuspend` / `onResume` lifecycle hooks** on the framework side. Effects can register cleanup that runs on suspend.
- **Persistence of reactive state** is more important. The signal that was "the user's current scroll position" needs to survive a backgrounded-and-killed-and-relaunched cycle. `createPersistentSignal` becomes load-bearing in a way it's not on desktop.
- **Plugin restart semantics** when the OS terminates the process. State has to be reconstructable from persisted form.

This is engineering work but well-understood. Every mobile framework has solved it. We follow standard practice.

## Bundle and binary size on mobile

The desktop kernel target is 1.5 MB; the mobile target is more sensitive (App Store Connect imposes size penalties on cellular downloads above 200 MB). The kernel itself is fine; what blows up bundle size on mobile is:

- **Bundled fonts** (`07-renderer/text-shaping.md` for context). Per-script fallbacks add up; on mobile we'd pick a smaller default set or rely more heavily on system fonts.
- **Plugin static-linking** all plugins into one binary increases per-app size (vs desktop's per-plugin separate dylib).
- **Per-architecture binaries** — iOS apps ship a single arm64 binary; Android apps usually need arm64-v8a + armeabi-v7a + x86_64 (for emulators).

Realistic mobile app size for a typical carbon-native app: 10–30 MB. Larger than a comparable Tauri Mobile app (which leverages the system webview for rendering); smaller than React Native (which bundles JS engine + minimal renderer + native modules).

## Person-time estimates if we ship

For prototype-only (Position B in `scope-question.md`):

- Initial port to iOS-as-target: 2–3 person-quarters of focused work. The renderer path A (CPU into platform surface). One platform-shape (iOS only).
- Plugin static-link build mode: 1 person-quarter, parallelisable.
- Documentation and a single example app: 1 person-quarter.
- **Total**: ~6 person-quarters / 18 person-months for a credible iOS prototype.

For GA (Position C):

- Everything above, plus Android port: another 6 person-quarters minimum.
- App store submission infrastructure: 1 person-quarter.
- Mobile-specific stdlib (`mobile.camera`, etc. capabilities + plugins): 4–8 person-quarters.
- Mobile devtools support: 2–4 person-quarters.
- Documentation, migration guides, mobile-specific tutorial: 2–3 person-quarters.
- Ongoing maintenance: at least 1 FTE forever.
- **Total**: ~24+ person-quarters of focused work plus ongoing FTE. That's a 2-year minimum project for a small team.

## What this means for v1.0

Even Position B is a 18-month project after v1.0 ships. Position C is 4+ years. **No version of mobile is on the v1.0 critical path.**

But the architectural keep-doors-open work in `keep-doors-open-rules.md` IS on the v1.0 critical path, because closing those doors costs more later. The honest stance:

- v1.0: desktop only, with door-keeping rules.
- v1.x: desktop polish.
- v2 (~18 months post-v1): make a deliberate decision based on real evidence (paying customers asking, market position, team capacity).
- v3+: implement Position B or C if v2 said yes.

## Open sub-questions

1. **Do we ever bundle a small webview for hybrid mobile?** WKWebView on iOS is system-provided and free; it's the path Tauri Mobile takes. We've rejected webview integration on desktop; do we hold the same line on mobile? The case for hybrid is stronger on mobile (system webview is genuinely good there). The case against is the same identity-erosion problem. Probably no, but worth re-examining specifically for mobile.
2. **Is there a "carbon-native runtime" app pattern, like Lynx?** Some mobile frameworks ship apps as bundles loaded by a single shared runtime app. Lynx, Hippy, Expo (somewhat) work this way. Not viable for App Store distribution but workable for enterprise distribution. Niche.
3. **What about iPadOS specifically?** iPadOS is interesting — it's iOS but with desktop-class scenarios. Carbon-native could plausibly target iPadOS as "desktop on a tablet" with a minimal iOS-port subset. Probably not its own target; just falls out of iOS support.
4. **Apple Watch / WatchOS?** No. Different paradigm. Not in scope.
5. **VisionOS?** Possibly the most interesting mobile-adjacent target — spatial computing apps with carbon-native's renderer-of-pixels-to-OS-surface model could plausibly work. Speculative; not v2.

These are all "if we ever ship" questions. The decision in `scope-question.md` comes first.

# Mobile — Research-Grade Prototype

v2 ships a mobile prototype, not GA. The goal is to prove the architecture survives mobile constraints, not to ship to the App Store.

## 8.1 Why iOS first

- Single OEM, narrow device matrix.
- Skia is already validated on iOS via the Flutter Engine; no GPU-backend work.
- Apple's tooling (xcodebuild, codesign) is well-documented.
- Sandbox model (per-app container, entitlements) maps to v2's capability/sandbox compiler more cleanly than Android's.

Android is the second target precisely because it's harder: heterogeneous OEMs, JNI boundary for plugins, ART/JIT vs our V8 snapshot.

## 8.2 What has to change

### Engine
- Replace the desktop window/event loop (winit) with `UIKit` view controllers (iOS) and `Activity`/`SurfaceView` (Android).
- Touch event routing: hit-testing is per-finger; the v1 single-pointer model becomes multi-pointer.
- DPI/scale: dynamic, per-display, with safe-area insets exposed as a top-level signal.
- Skia GPU backend: Metal on iOS (already used on desktop macOS), Vulkan/GLES on Android.
- App lifecycle: `applicationDidEnterBackground` etc. become `onSuspend`/`onResume` lifecycle hooks. Char gains `effect.foreground` / `effect.background` scopes.

### Plugins
- Native plugins are static-linked (`.a`/`.so`) on mobile; iOS forbids dynamic library loading outside the app bundle.
- Plugin set is therefore baked at build time; `carbon plugin add` for mobile builds rebuilds.
- WASM plugins (item 3.1) work as-is; Wasmtime supports both targets. They become the default path for mobile extensibility.
- Permissions map to Info.plist entitlements (iOS) and `AndroidManifest.xml` permissions; the capability compiler (item 4.1) emits both.

### DSL/Framework
- No DSL changes. The point of the labelled-statement design is that it's parser-portable.
- Char gains a `Platform` capability signal: `if (platform.is.mobile) { ... }`.
- Layout: `effect.layout` (item 1.3) gets a mobile-specific phase for safe-area / orientation changes.

### Build
- New target: `carbon build --target ios-aarch64`. Wraps `xcodebuild`; emits `.ipa`.
- Android: `carbon build --target android-arm64`. Wraps Gradle; emits `.apk`/`.aab`.
- Hot-reload over USB / wifi using the existing devtools CDP transport (item 6.4).

## 8.3 Scope cuts (deliberate)

Not in the v2 prototype:
- Push notifications (platform service abstraction — needs design).
- Background tasks beyond a 30s grace period.
- iCloud / Google Drive integration.
- App Store / Play Store submission tooling (manual pipeline).
- Tablet-specific layouts (the prototype targets phone, runs unscaled on tablet).
- Animation parity with native UIKit/Material — Carbon stays Skia-uniform.

## 8.4 Goals & non-goals

**Goal:** the counter-app and one stdlib showcase (the virtualised table at 7.4 with 100k rows) run at 60 fps on an iPhone 13 and a Pixel 6, on a build produced by `carbon build --target ios-aarch64` / `android-arm64` from an unmodified desktop project.

**Non-goal:** App Store-shippable. The prototype is for engineering validation, demos, and architecture lessons that flow into v3.

## 8.5 Risks

- iOS background-execution restrictions break long-lived plugin processes. Mitigation: on mobile, "process-isolated" plugins fall back to in-process — sandbox v2 carries the security weight.
- Skia binary size on mobile (>10 MB) inflates the app bundle. Mitigation: build Skia with selective backends and feature flags; target <8 MB.
- Apple review for non-WebKit JS engines. Carbon embeds V8 — historically allowed for app-internal scripting but not user-loadable code. Mitigation: AOT snapshot (item 1.5) makes JS look like static code at review time.

## 8.6 Effort

Multi-quarter. iOS prototype: one quarter in v2's tail. Android: trails by another quarter, lands early v3.

## 8.7 What lands in v2 specifically

- iOS: counter-app + table demo running on device; signed builds via `carbon build --target ios-aarch64`; documented setup.
- Android: feasibility prototype (counter-app only); no signing pipeline.
- DSL/Framework: `Platform` signal, `effect.foreground`/`effect.background`, safe-area layout primitives.
- Capability compiler: Info.plist + AndroidManifest emission.
- Devtools: USB-attached debugging via CDP.

Everything else (push, background, store submission) is documented as v3 scope.

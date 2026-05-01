# What carbon-native is not

When people hear "desktop framework + JavaScript," they map carbon-native onto something they already know. Most of the time they're wrong. This file is the list of things people *think* carbon-native is, and how the truth diverges. It exists because at least a third of the source material in `carbon-ideas/` was written by someone who'd assumed one of these frames and proposed work that only makes sense under that frame.

## Not Electron

Electron embeds Chromium plus Node.js inside every app. That's why an Electron "Hello World" is around 150 MB. Each Electron app ships a full browser engine and a full Node.js runtime, even if the app uses three percent of either.

Carbon-native ships neither. There is no V8. There is no Blink. There is no Chromium. There is no Node.js. There is no `node_modules` in the deployed binary. There are no browser-platform APIs (`document`, `window` as in DOM, `localStorage`, `fetch` from the browser, `Service Worker`, `IndexedDB`, etc.). The JS runtime is QuickJS, which is a tiny embeddable interpreter that fits in around 700 KB and runs the JS spec faithfully but provides none of the browser surface.

What this means in practice: anything in the source material that proposes "let's optimise our V8 startup snapshot" or "let's pre-compile shaders for our Skia/GANESH context" or "let's use IndexedDB for offline storage" is talking about a different framework. Those proposals get rejected on sight in this roadmap.

## Not Tauri

Tauri is the closest comparison and the one most people will reach for. The shapes look similar at a distance: small Rust core, JS app code, native plugins, capabilities-based security. The differences are real and load-bearing.

Tauri uses **the OS-provided webview** (Edge WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux) to render its UI. The "JS app" is HTML and CSS and DOM-manipulating JS, running in a browser engine that the OS happens to provide rather than the framework bundling. This is why Tauri apps are small (around 3–8 MB) — they don't ship a browser, they borrow the user's. But it's also why Tauri apps inherit every quirk of three different browser engines, why their CSS rendering varies by OS, why they can't render headlessly for tests, and why "carbon's UI looks slightly different on Linux" is a permanent Tauri reality.

Carbon-native does not use a webview. There is no WebView2 dependency on Windows, no WKWebView on macOS, no WebKitGTK on Linux. The UI is JSX rendered directly into a pixel buffer by tiny-skia. The same code produces pixel-identical output on every OS, in CI, headlessly, without a display attached. That's the bet, and it's the reason we accept the costs (writing our own text shaping, writing our own accessibility integration, writing our own form components instead of borrowing browser ones).

This means: anything that proposes "let's embed a webview here for the rich-text editor" or "let's bridge to the browser for OAuth" or "we need CSP defaults" is talking about Tauri's problem space, not ours. We don't have a CSP because we don't have a webview to apply it to. We don't have an OAuth-in-a-secondary-webview pattern because the whole solution is "spawn the system browser and listen on a localhost port."

## Not a multi-framework runtime

A recurring proposal in the source material is "let's make carbon-native render React, Vue, Svelte, Preact, Lit, all of them — through a DOM-less adapter layer." The argument is that this would maximise audience and let teams reuse existing components.

We are not doing this. The cost of a DOM-less framework adapter is not a few weeks of glue; it's reimplementing the parts of the DOM specification that the framework reaches for. ResizeObserver. IntersectionObserver. MutationObserver. Shadow DOM. The Web Animations API. `getBoundingClientRect`. Each one is its own implementation that has to behave correctly for the framework to behave correctly. The end state is that we've built a partial browser to host React, and React still doesn't quite work right because we missed an edge case in its `useLayoutEffect` cleanup ordering. This is exactly the trap React Native fell into and is still climbing out of.

Carbon-native commits to **Solid as the framework**, full stop. There is an open question in `08-framework-layer/` about whether to layer extensions on Solid or replace it with a purpose-built reactive system, but that is a Solid-or-better choice, not a Solid-or-React choice. Other frameworks are not on the table.

This means: anything that proposes "let's add a React adapter" or "we should support Vue" or "framework-agnostic templates" is rejected on sight. The framework promise is intentionally narrow.

## Not a webview wrapper, even partially

Some source material proposes a "webview island" feature — a way to embed an OS webview *inside* a carbon-native window for specific subtrees. The use case is "what about Stripe Checkout? what about embedded YouTube? what about an OAuth flow that demands a real browser?"

This isn't on the v1 path, and the default answer past v1 is also no. The reason: the moment carbon-native ships a webview escape hatch, every developer's first instinct will be to use it for things that don't actually need a webview, because building forms in a webview is faster than building forms in JSX-on-tiny-skia. Within a year, "carbon-native apps" would predominantly be webview-based apps with a thin native shell — i.e., Electron, but with extra steps. The whole pitch dies.

The accepted alternative for OAuth and similar flows is "spawn the system browser, listen on a localhost callback." That is a pattern with a thirty-year track record (`xdg-open` on Linux is from 2004, `NSWorkspace` on macOS is older). It works fine. It doesn't compromise the framework's identity.

## Not a server, not a CLI host, not a daemon

Carbon-native is for desktop *applications* — programs with a window that the user interacts with. It is not for servers (use a Rust web framework). It is not for CLI tools (use a Rust CLI framework). It is not for background daemons (use systemd). It is not for embedded devices (use Slint or no framework at all).

The runtime assumes a single window will be opened (multiple windows are supported but optional). It assumes a graphics surface exists (`OffscreenWindow` exists for headless tests, but that's a dev-time facility, not a production target). It assumes the user is sitting in front of a screen.

This means: anything that proposes "let's also support running carbon-native in a container without a display" or "let's make it work as a background service" is rejected. Those are different products.

## Not a mobile framework, not a web framework — pending decisions

The source material has substantial proposals for shipping carbon-native to iOS and Android, and to a WASM web target. **Both are deliberately open questions, not commitments.** They live in `12-mobile-migration/` and `13-web-migration/` respectively.

The default position for v1 is: carbon-native is desktop-only. Mobile and web are evaluated on their own merits later, with the explicit understanding that "we promised mobile in the marketing" is the kind of commitment that has killed every framework that made it before shipping a credible desktop story first. Flutter spent five years on mobile before its desktop story was usable. React Native spent six years before there was a credible web target. Carbon-native does the desktop story first; the rest is decided later, ideally with paying customers asking for it.

Anything in the source material that asks v1 to "keep mobile in mind as we design" is acceptable as long as it doesn't add scope to v1; it gets recorded in `12-mobile-migration/keep-doors-open-rules.md` as a *constraint* on v1 work, not a v1 deliverable.

## Not a runtime for arbitrary untrusted code

Carbon-native's threat model for v1 is: **trusted developer, signed plugins from the developer or vetted third parties**. We do not assume the JS app code is malicious. We do not assume plugins are malicious. We do not run untrusted code in a sandbox.

This is different from a browser, which assumes every page is potentially adversarial. It is different from a smart-contract platform, which assumes every contract is potentially adversarial. It is different from VS Code, which runs untrusted extensions in a separate process.

The capability system in `04-security-and-capabilities/` is not primarily a defense against malicious plugins. It's primarily a *clarity tool* — it lets a code reviewer see what a plugin needs, lets a static analyser flag drift, lets a user understand what they're consenting to when they install a plugin. It also provides defense-in-depth against bugs (a buffer overflow in a plugin can't write to arbitrary paths if it doesn't have `fs.write` capability). But "untrusted plugin" is a v2+ problem, not a v1 problem. The proposed solutions for it (subprocess plugins, WASM plugins, microVM plugins) are evaluated in `03-plugin-system/sandboxing-tiers.md`.

This means: anything that proposes "let's verify the IPC parser in F\*" or "let's run plugins in a microVM" or "let's add anti-tamper attestation" is solving a problem we don't have at the trust level we ship at. Those proposals are not rejected forever, but they're rejected for v1.

## Not Slint, not Flutter, not React Native, not Iced, not Druid

People will compare us to other native frameworks. Each comparison teaches something different.

**Slint**: similar size budget (a Slint binary can be under 1 MB). But Slint's authoring language is a custom declarative DSL, not JS — that's a much narrower audience. We accept their size discipline as inspiration; we reject their authoring story.

**Flutter**: Flutter's renderer (Skia, then Impeller) is GPU-first and powerful, but their binary is 20+ MB and their dev-loop hot-reload is famously good. We accept their hot-reload ambition; we reject their renderer choice and binary cost.

**React Native**: target audience overlap is real (JS developers building native UIs). But React Native is mobile-first, web-second, desktop-as-an-afterthought. We accept their JSI (host objects accessible from JS) as architectural inspiration; we reject their mobile-first product shape.

**Iced / Druid / egui**: pure-Rust UI frameworks. The right choice if you write Rust. We're not writing Rust app code; we're writing JS app code. Different product.

**Tauri**: see "Not Tauri" above. Closest comp, biggest competitive overlap.

**Electron**: see "Not Electron" above.

## Summary: the negative space

If you're proposing a feature for carbon-native, run it through these tests:

1. **Does it require a webview anywhere?** If yes, it doesn't fit.
2. **Does it require V8, Chromium, or any browser-shape runtime?** If yes, it doesn't fit.
3. **Does it require us to support multiple frameworks?** If yes, it doesn't fit.
4. **Does it assume the kernel can grow past 1.5 MB?** If yes, push it into a plugin or reject.
5. **Does it assume untrusted code is the threat model?** If yes, it's v2+, not v1.
6. **Does it assume mobile or web is a 2026 deliverable?** If yes, it's a separate decision in `12-` or `13-`.

If the feature passes all six, it has a place in this roadmap. If it fails any of them, it doesn't.

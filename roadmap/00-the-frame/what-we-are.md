# What carbon-native is

Carbon-native is a desktop application framework. The unit of value it delivers is: **the developer writes a small JavaScript-and-JSX app, and the user receives a small native executable that opens a window, renders cleanly, runs fast, and ships in the box only the things this specific app needs.**

That sentence has more decisions in it than it looks like. Let me unpack each one, because every word is doing work.

## "A small JavaScript-and-JSX app"

The developer writes their UI in JSX, with reactive state managed by Solid. They use ordinary TypeScript imports for everything else. There is nothing exotic about authoring an app — if you can build a Solid web app, you can build a carbon-native app, modulo the fact that you don't have a DOM and your "imports" can include native plugins.

Why JS at all? Because the alternative — making the developer write Rust or Zig for UI work — has been tried, and the result is a market of one (Slint, Tauri's Leptos integration, etc.). Native UI in a non-JS language is a tiny niche. JS is the language UI developers actually live in.

Why Solid specifically, not React or Vue or Svelte? Two reasons. First, Solid's reactive primitives map cleanly onto a non-DOM rendering model — its compiled output is a tree of `createEffect` calls that read signals and update properties, which is exactly what we need to drive a tiny-skia paint loop. React's virtual-DOM model is the wrong shape; you'd be running a VDOM diff to produce a draw list, which is wasted work twice over. Second, Solid's compile output is small and tree-shakable, which matters when the entire bundle has to fit in QuickJS bytecode. There is a separate decision in `08-framework-layer/` about whether Solid stays the framework or whether we replace it with something purpose-built; that decision is open. But the *shape* of the framework — fine-grained reactivity, no virtual DOM — is settled.

Why JSX, not a custom DSL of our own? Because JSX is what every UI dev knows, and tooling already exists for it. We do have a small set of DSL-style extensions on top of TypeScript (`@needs` for capability declarations, `asset()` for content-addressed bundling, etc.), but those are *additions*, not a new language. The question of how much DSL is healthy is open in `06-dsl/`, but JSX itself is settled.

## "The user receives a small native executable"

The deliverable is one binary per platform — `.exe`, `.app`, ELF — that the user double-clicks. There is no Node.js runtime alongside it. There is no browser engine alongside it. There is no Electron-shape `node_modules` to ship.

"Small" means **under 1.5 MB for the kernel** (`carbon-mini.exe`). That number is not arbitrary. Tauri ships at around 3–8 MB depending on what plugins are bundled. Electron ships at around 100–250 MB. Slint apps ship at around 5–15 MB. Flutter desktop ships at around 20–40 MB. If carbon-native is 5 MB, it's better than Electron but indistinguishable from the rest. If it's 1.5 MB, it's the smallest credible desktop framework on the market, and that's a marketable line. The kernel is currently around 6.3 MB because some things that should be plugins are still statically linked; closing that gap is the whole of `02-binary-size-and-cold-start/`.

"Native" means it's a real OS-level program. It opens an OS window via `tao` (cross-platform windowing). It receives input events through the OS event loop. It paints to a pixel surface managed by `softbuffer`. It does not embed a browser, a Java runtime, a .NET runtime, or any other heavy guest.

## "Opens a window, renders cleanly, runs fast"

The renderer is **tiny-skia**, which is a CPU rasterizer (a Rust port of Google's Skia, but specifically the software-rendering paths). Not Skia/GPU. Not wgpu. Not Vello. Not Impeller. The whole runtime paints into a pixel buffer using only the CPU, and then hands that buffer to the OS compositor for display.

Why CPU? Because GPU rendering for desktop UIs has a long tail of operational pain that doesn't pay off for typical app workloads. Driver bugs, shader compilation jank, GPU device-loss recovery, swap-chain configuration per OS, color-space mismatches, and the inability to render headlessly without a display attached — these are all problems we don't have. The cost is that we can't do effects that genuinely need GPU compute (real-time video filters, complex path rendering at high resolution, etc.). But typical desktop UIs don't need those. For the few apps that do, there's an opt-in `carbon-canvas` plugin that pulls in `wgpu` only when needed.

There's a hidden cost to this choice that the source docs mostly handwave: with no GPU shaping, we have to do text shaping ourselves. Real shaping (right-to-left text, Indic scripts, CJK with ligatures, mixed-direction lines) is several megabytes of code (HarfBuzz + ICU, or their Rust equivalents). That's the topic of `07-renderer/text-shaping.md`, and it's the single largest engineering bill nobody had budgeted in the source material.

"Runs fast" means: under 100 ms cold-start to first frame on a 2020-era laptop, idle CPU under 0.5%, idle memory under 80 MB RSS, every input event handled within one frame (16 ms at 60 Hz, 7 ms at 144 Hz). Those targets are tracked in CI per `16-performance-baselines/`. We are not currently meeting all of them, but they're achievable with the work in `02-binary-size-and-cold-start/` and `16-performance-baselines/`.

## "Ships in the box only the things this specific app needs"

This is the part that distinguishes carbon-native from Tauri and Electron, and it's worth being specific.

The kernel `carbon-mini.exe` contains: window management, the event loop, the layout engine (Taffy), the text rasterizer (fontdue), the CPU rasterizer (tiny-skia), the JS engine (rquickjs/QuickJS), the bundle loader, and a plugin loader. That is all. It is not a browser. It is not a runtime that "supports many features"; it supports a small set of features and delegates the rest.

Everything else — audio, image decoding, HTTP, SQLite, system tray, notifications, file dialogs, OS keychain, biometrics, clipboard, GPU canvas — is a **plugin**. Plugins are real native libraries (`.dll`/`.so`/`.dylib`) that ship separately and are loaded only when the app declares it needs them in its `carbon.toml`. An app that only needs the clipboard ships only the clipboard plugin. An app that doesn't open windows for the GPU never pays the cost of `wgpu`.

This is also the layer where the security story lives. Each plugin declares the capabilities it needs (`fs.read: paths=["./data/**"]`, `clipboard.read`, `net.http: urls=["https://api.example.com/"]`). The app's manifest grants those capabilities. The runtime enforces them at the host boundary. The build pipeline collects the union into a lockfile checked into version control, so a code reviewer sees in the PR diff when an app's capability surface changes. This is what Tauri v2 calls "capabilities," and it's the second thing carbon-native is genuinely building toward beyond just being smaller — making capability declaration a derived, machine-checked artifact instead of something the developer hand-writes and forgets to update. The full story is in `04-security-and-capabilities/`.

## "And ships fast"

Building a carbon-native app should be fast enough that the developer doesn't context-switch while waiting. Cold rebuild on a 200-file project should be under 5 seconds. Warm rebuild after editing one file should be under 100 milliseconds. Hot module reload — saving a file in your editor and seeing the change in the running app — should be under 250 milliseconds end-to-end, with state preservation (scroll positions, expanded panels, form contents).

We are not there today. The current pipeline (Bun + Babel + Vite-style transforms + bytecode compilation + lz4) is around 1–3 seconds cold, with no incremental cache. Closing the gap is the whole of `05-build-pipeline/`.

## What carbon-native is for

The kind of app that should be built on carbon-native: a small productivity tool, a developer utility, a niche desktop client, a chat client, a documentation reader, a paint program, an audio editor, a code editor, a file manager. Things in the 100 KB to 5 MB range as a JS bundle, with a native plugin or two for OS integration, that the user installs once and uses for years.

The kind of app carbon-native is **not** for: a web app that someone is wrapping in a window because they don't want to build a real desktop app. That's what Electron is for, and Electron is still better at it. Carbon-native's value proposition is "a real native desktop app, written in a stack a JS developer recognises." If your app needs a webview, an iframe, ad-tech tracking, or first-party React DOM — that's a different framework's problem.

## What "v1.0" of carbon-native means

v1.0 is the version where we stop apologising. Where the kernel is under 1.5 MB. Where the plugin ABI is stable enough that an external author can build a plugin and ship it without us breaking them on the next release. Where there's a working updater with rollback. Where the dev-loop is under 250 ms HMR. Where the docs site exists and the tutorial gets a developer from `carbon create` to a notarized signed installer in two hours. Where capability codegen is real and a reviewer sees capability deltas in PRs. Where Solid + tiny-skia + plugins is a stack we'd recommend without disclaimers.

We are roughly at v0.1 today. The roadmap from here to v1 is everything in folders `01-` through `16-`. v0.5 is the production-shippable internal tool — usable by the team, not yet by strangers. v1.0 is the version with which we stop saying "well, but..." when describing carbon-native to people.

Things past v1 — mobile, web, AI tooling, distributed plugins, visual editor — are open questions that have their own folders (`12-`, `13-`, `14-`). They are deliberately not committed to.

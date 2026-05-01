# The playground

A web-based interactive editor where someone curious about carbon-native can write code in their browser and immediately see what it does, without installing anything. Every modern framework has one — Solid's playground, Vue's playground, Svelte's REPL, Preact's CodeSandbox templates, Astro's tutorial sandbox. They are the highest-leverage onboarding tool available, because they convert "this thing might be interesting" into "I just made something work" in under sixty seconds.

This file describes what the v1.0 playground is, what it doesn't try to be, and how it ties to the docs site (`docs-site.md`) and the web-target decision (`13-web-migration/`).

## What the v1.0 playground is

A page on the docs site at `/playground` (or similar) that shows:

- A code editor on one side (Monaco or CodeMirror; same as the rest of the framework ecosystem).
- A rendered carbon-native app on the other side, updating live as the code changes.
- A small set of pre-baked examples (counter, todo list, settings panel, JSON formatter) accessible from a dropdown — the same examples we feature in the tutorial.
- A "share" button that produces a URL with the code embedded, so a developer who wants to ask for help can paste the URL and have the recipient see exactly the same code-and-result.

The thing being rendered in the playground IS a carbon-native app — running on tiny-skia compiled to WebAssembly, with QuickJS-in-WASM as the JS engine. Same stack as the desktop runtime, just running in the browser via WebAssembly. The fidelity is high because there's no translation layer; the same kernel is rendering, just into a `<canvas>` element instead of a window.

## What it explicitly is not

It is not:

- **A production-grade development environment.** No filesystem (you can't `import` arbitrary files; the playground works with single-file snippets). No native plugin support (the WASM runtime can't `dlopen` Rust dylibs in the browser). No notifications, no system tray, no clipboard cross-tab access. The playground is a *demonstration* runtime, not a development runtime.
- **The web target's only purpose.** If the web target ships (per `13-web-migration/`), the playground is one use case; production embedding is another, separate use case. The decisions in `13-web-migration/` cover the broader question.
- **A multi-file IDE.** Each playground session is a single file. For multi-file work, the user installs carbon-native locally.
- **A way to publish carbon-native apps to the web.** "Publish to web" is `13-web-migration/`'s domain; it's a deliberate decision, not an automatic playground capability.

## Why this is on the v1.0 path

Two reasons:

1. **Onboarding conversion**. The friction between "I read a tweet about carbon-native" and "I have actually run a carbon-native app" needs to be near-zero. The install-CLI-and-create-project path is genuinely fine but loses about half the curious-but-not-committed audience. The playground catches that audience.
2. **Smoke testing the WASM target**. Every release of carbon-native, the playground gets compiled to WASM. If something we did to the kernel breaks WASM compilation, we find out at release time, not when we eventually want to ship a real web target. The playground is the canary.

The v1.0 playground commits us to: (a) tiny-skia builds for `wasm32-unknown-unknown` cleanly; (b) QuickJS works in WASM; (c) the bytecode loader works; (d) JSX → bytecode pipeline can be invoked from a browser context. Each of these is approximately true today but not actively maintained. The playground's existence forces the maintenance.

## What it costs

Building the playground:

- A small carbon-mini build configured for WASM target. Removes parts of the kernel that don't apply (no plugin loader, no file watchers, no `tao` windowing — replaced by browser canvas + browser event loop). Probably 1 person-month if the kernel is already friendly to this; longer if there's plumbing to fix.
- A web frontend (the editor + render-target panes) hosted on the docs site. Astro+MDX site can host it. Editor: Monaco or CodeMirror, both have well-known integration patterns. ~1 person-month of frontend work.
- Pre-baked examples: same as the tutorial's stages. The tutorial author (`tutorial-strategy.md`) writes these once.
- "Share" mechanism: encode code in URL fragment, base64 + LZ-compressed. Stateless — no server. Free.

Total: ~2–3 person-months of focused work, much of it parallelisable with other v1.0 work.

Ongoing cost: the playground breaks if the kernel breaks WASM compilation. CI gate (in `16-performance-baselines/ci-guards.md`) runs the playground build on every release; failure blocks release.

## What it depends on from other epics

- **`13-web-migration/`** — the playground's render-target IS the web target, in narrow scope. Even if we don't commit to a full web target (Position A in `scope-question.md`), we need at least a "playground-only" web target (Position B). The playground doesn't force Position C.
- **`05-build-pipeline/`** — the playground compiles user code in the browser. The Babel + bundler + bytecode pipeline has to run in a browser context. Either we compile a Wasm version of the pipeline, or we run a server-side compile service. Probably the latter for v1.0 (simpler) — the playground sends user code to a tiny stateless function (Cloudflare Worker, AWS Lambda) which compiles and returns bytecode.
- **`07-renderer/headless-and-snapshot-tests.md`** — the same `OffscreenWindow`/render-to-buffer infrastructure backs both the playground (render to canvas) and snapshot tests (render to PNG). One mechanism, two uses.
- **`15-documentation-and-onboarding/docs-site.md`** — the playground is hosted on the docs site at a known URL.
- **`15-documentation-and-onboarding/tutorial-strategy.md`** — the tutorial's "try this in your browser" links go to playground URLs with the relevant code pre-loaded.

## What's deferred to v2+

- **Multi-file editing.** Real projects need it. Playground sessions stay single-file; "real work" graduates to local install.
- **Live IPC log inspector embedded in playground.** Useful for understanding capability flow. Defer.
- **Plugin sandbox in playground.** Running real plugins requires real DLL loading or WASM-compiled plugins; neither fits a playground use case well. Defer indefinitely.
- **Custom playground forks for educational contexts.** "Embed this carbon-native runtime in our coding bootcamp's exercise platform." Useful but niche; defer.
- **Scene-graph live editor.** Hover an element in the rendered output, see its source location, edit attributes interactively. Useful but substantial work. v2.

## What v1.0 success looks like

A developer who has never heard of carbon-native lands on the docs site, clicks "Playground," sees a counter app, modifies the increment value, sees the change reflected in 200ms, says "huh, that's cool," and reads the rest of the docs. From there they decide to install locally.

The tutorial uses playground links inline ("here's what we just built — try it in your browser" with a pre-loaded snippet). Each tutorial chapter has a working playground state.

The playground gracefully handles WASM-compilation failures (a clear error message saying "this code didn't compile, here's why" rather than a blank screen).

The hosted bundle is small enough to load over a 4G connection in under 5 seconds. (Realistic target: ~3 MB compressed, of which ~2 MB is QuickJS-WASM and tiny-skia-WASM, ~500 KB is the editor UI, ~200 KB is a tutorial example bundle.)

## The case for shipping it earlier than v1.0

A v0.5 playground (working but rough) is more valuable than a v1.0 polished playground that ships a year later. Marketing-wise, the playground IS the demo that gets shared on social media. Without it, every "check out carbon-native" link goes to either docs (boring) or GitHub (intimidating).

Realistic plan: a rough playground in v0.5 (counter and todo only, server-side compile, Monaco editor, single page); polished in v1.0 (full example set, share-link encoding, error handling). The v0.5 version is enough to start gathering interest; the v1.0 version is the version we point at as the official tour.

## Open sub-questions

1. **Server-side compile or browser-side compile?** Server-side is simpler, requires a tiny stateless function. Browser-side compile (Wasm-compiled Babel + Wasm-compiled bytecode compiler) avoids the server cost but requires substantial extra work. v0.5 server-side; revisit for v1.0 if browser-side becomes feasible cheaply.
2. **Hosting and cost.** Cloudflare Pages + Workers is essentially free at any reasonable traffic. AWS Lambda + S3 + CloudFront also works. Pick one; don't agonise.
3. **Playground rendering at high DPI.** The browser canvas's `devicePixelRatio` plumbing has to be handled correctly so the playground doesn't look blurry on Retina-class displays. Worth getting right; small additional work.
4. **Dark mode in the playground.** The editor and the rendered output both need to respect the docs site's theme (or have their own toggle). Probably their own toggle, with sensible defaults. Worth getting right for accessibility.
5. **Playground analytics — are we collecting "people use this" data?** The whole framework is anti-telemetry. The playground SHOULD be too — no event collection on individual sessions; aggregate-only "how many people loaded the playground page today" via the docs hosting platform's standard analytics is fine. Anything more is mission creep.

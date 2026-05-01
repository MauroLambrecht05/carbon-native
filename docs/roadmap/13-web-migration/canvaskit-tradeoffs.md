# CanvasKit / tiny-skia-in-WASM tradeoffs

This is a feature brief, not a decision file. It exists to make the technical reality of "Skia in a browser tab" concrete enough that the call in `scope-question.md` is informed. It documents the size envelope, the performance ceiling, and the specific places where the source material's claims are reckless.

If you have read `production/long-roadmap/03-v3.md`, you have seen the line: *"Performance parity within 2× of desktop for typical UI."* That line is the thing this file argues against. The realistic gap is 5–10× on non-trivial scenes, and pretending otherwise sets up the entire web-target effort to ship and immediately disappoint. This file establishes the honest envelope.

## Two technical options for the renderer

When the source material says "Skia in WASM," it conflates two distinct technical approaches that have different costs.

### Option 1: canvaskit-wasm (Google's official Skia-WASM build)

`canvaskit-wasm` is the WebAssembly build of Skia maintained by the Skia team at Google. It exposes Skia's full canvas API to JavaScript — paths, paints, gradients, image filters, color filters, blend modes, the works. It is the same renderer that powers Flutter Web. Size at gzipped, with all features enabled, is around 2.6 MB; with codecs and PDF support stripped (which the source material's "minimal" proposal alludes to), it drops to roughly 1.5–1.8 MB gzipped.

**What it buys:**
- Battle-tested. Real apps (Flutter Web, the LottieFiles preview, Google's internal tools) ship CanvasKit at scale. Bugs are found and fixed by Google directly.
- Full Skia surface area. Every effect, every filter, every blend mode the desktop renderer supports also works on web.
- A real GPU path via WebGL/WebGPU. Where the desktop tiny-skia runtime is CPU-only, CanvasKit can use the browser's GPU through WebGL. This *partially* recovers some of the perf gap on scenes that tiny-skia (CPU) handles slowly.

**What it costs:**
- Size. 1.5–2.6 MB gzipped is most of the WASM budget on its own. The carbon-native runtime, the QuickJS interpreter, the Solid app code, plus assets all have to fit alongside it. Total cold-load envelope on first visit lands somewhere between 4 and 8 MB gzipped depending on aggressive trimming.
- Mismatch with desktop. The desktop renderer is *tiny-skia*, a Rust port of a *subset* of Skia (specifically the software-rendering paths). CanvasKit is full Skia, with features tiny-skia does not have. If the web build uses CanvasKit and the desktop build uses tiny-skia, the rendering output is *not pixel-identical* — there are subtle differences in path stroking, anti-aliasing edge behaviour, and gradient interpolation. The "same components, same output everywhere" promise that motivates the framework gets broken at the renderer level.
- License. CanvasKit is BSD-3-Clause, which is fine, but CanvasKit pulls in a tail of dependencies (font rendering, PNG decoding, etc.) whose individual licenses need to be tracked. The desktop carbon-native build dodges most of this by using Rust-ecosystem alternatives.
- Less control over the binary contents. Trimming CanvasKit's binary size requires understanding Skia's GN build system and rebuilding from source — much more involved than `cargo build --no-default-features` on the desktop side.

### Option 2: tiny-skia compiled to wasm32-unknown-unknown

`tiny-skia` is the Rust software rasterizer carbon-native uses on desktop. It compiles to WASM cleanly because it has no platform-specific dependencies (no GPU, no OS-specific glyph rendering, no async). The same crate, the same code, the same outputs.

**What it buys:**
- Pixel-identical output to desktop. The same rasterizer producing the same pixels means the "same components everywhere" promise holds at the rendering level. This is the *single biggest* architectural advantage carbon-native could claim against Flutter Web.
- Smaller. tiny-skia is ~700 KB on desktop; its WASM build is around 600–900 KB depending on optimisation flags. That's substantially less than CanvasKit even minimally trimmed.
- Same Rust toolchain. The desktop build uses `cargo`; the WASM build uses `cargo build --target wasm32-unknown-unknown`. Same source tree, same dependencies, no parallel C++ build to maintain.
- Same performance characteristics as desktop. Whatever's slow on desktop tiny-skia is slow on web tiny-skia, predictably. No surprises from a different rasterizer with different strengths.

**What it costs:**
- CPU-only. tiny-skia has no GPU path — neither on desktop nor on web. The browser's GPU is sitting right there, unused. For non-trivial scenes (large tables, complex animations, large rasterised regions) this is a real ceiling. CanvasKit-with-WebGL can do things tiny-skia-in-WASM cannot.
- Less battle-tested in WASM. tiny-skia compiles to WASM and works, but it has not been deployed at the scale CanvasKit has. Bugs found in production are ours to fix; nobody else is finding them first.
- Same feature gaps as desktop. tiny-skia is a *subset* of Skia. Some image filters do not exist. Some path operations behave differently at the edges. These limitations apply equally on desktop and web, which is consistent — but it means we cannot offer "richer effects on web" as a marketing point.
- WASM SIMD support is uneven. tiny-skia's hot loops can use Rust's portable SIMD on desktop; in WASM, this requires `wasm-simd` target features, which are still in various states of stable-vs-not across browsers. Safari's WASM SIMD support is the laggard. Without SIMD, raster perf drops another 30–50%.

### Which to pick

The architectural-cleanness argument favours tiny-skia: same renderer everywhere, same outputs, same code path. The pragmatic-perf argument favours CanvasKit: GPU path, well-tested, faster on the scenes that matter.

If we ship Position B (playground-only), tiny-skia-in-WASM is the better fit: the size budget matters more than the perf ceiling, the docs playground rarely renders 100k-row tables, and the architectural-cleanness story is the marketing axis we'd use.

If we ship Position C (production embed), CanvasKit becomes harder to avoid: production users *will* throw 100k-row tables at the renderer, and tiny-skia-in-WASM will visibly choke. Perf parity expectations are real for production. The "different renderer than desktop" wart is acceptable in exchange for not having Flutter-Web-shape complaints.

This is itself a sub-decision; the call is downstream of the position chosen in `scope-question.md`.

## Size envelope, explicitly

Promises about web bundle size are easy to make and hard to keep. Here's the math, made specific.

A carbon-native web bundle, on cold visit, has to deliver:

- **The rendering runtime.** tiny-skia-in-WASM (~700 KB gzipped) or canvaskit-wasm (1.5–2.6 MB gzipped depending on trim).
- **The JS engine.** QuickJS-in-WASM is around 350–500 KB gzipped. Alternatively, browser-native V8 (free, but introduces engine divergence; the JS the user wrote runs on a different interpreter than the desktop bytecode-compiled equivalent).
- **The carbon-native runtime glue.** The Rust code that drives the framework — scheduler, layout (taffy), text rasterization (fontdue), the bundle loader. Compiled to WASM, this is ~400–600 KB gzipped.
- **The Solid framework.** ~10 KB gzipped. Negligible.
- **The application code.** Highly variable; a "hello world" is ~5 KB, a real app is 50–500 KB.
- **Fonts.** A single subset font is ~30–50 KB woff2; full Latin coverage is ~80–120 KB; CJK is much larger and typically streamed lazily.
- **Assets.** Images, icons, anything `asset()`-resolved. Highly variable.

The realistic envelopes:

- **Minimal "hello world" with tiny-skia-in-WASM**: ~1.5 MB gzipped on cold visit. Roughly equivalent to a moderately-sized React app (which is ~1 MB gzipped including a few common libraries).
- **Realistic playground / docs example with tiny-skia-in-WASM**: ~2.0–2.5 MB gzipped.
- **Minimal "hello world" with canvaskit-wasm (trimmed)**: ~2.5–3.0 MB gzipped.
- **Realistic production embed with canvaskit-wasm (full)**: ~4–6 MB gzipped on cold visit.

For comparison: a large React app with several heavy libraries is around 1–2 MB gzipped. Flutter Web's "Hello World" is ~1.5 MB gzipped. Carbon-native's web target is competitive at the low end and worse at the high end, mostly because of the renderer.

This is the budget. The source material's "<2 MB gzipped including CanvasKit" target is achievable for a stripped tiny-skia + minimal app build, but is unrealistic for any real production app on CanvasKit. Promises in marketing should reflect the realistic ceiling, not the stripped-minimum case.

### What "cold visit" means and why it matters

A user navigates to `https://carbon-native.dev/playground` for the first time. Their browser has nothing cached. The total bytes-on-the-wire to first interactive frame is the cold-visit envelope. On a 50 Mbps connection (typical home broadband) a 4 MB gzipped bundle takes about 700 ms to download; on a 5 Mbps mobile connection it takes 7 seconds.

Past the download, there's compile-and-instantiate time. WASM compile is roughly 100 ms per MB of unzipped binary on a 2020-era laptop, longer on mobile. A 5 MB unzipped WASM blob is ~500 ms of compile work on top of the download. Then the JS bytecode load happens, then the first frame paints.

The honest cold-visit-to-first-frame numbers:

- **tiny-skia + QuickJS, trimmed, fast network**: 1.5–2 seconds.
- **canvaskit-wasm + QuickJS, full features, fast network**: 3–5 seconds.
- **canvaskit-wasm, mobile network**: 8–15 seconds. This is unacceptable for production embed.

Mitigations exist (streaming compile via `WebAssembly.instantiateStreaming`, code splitting, deferred font loading, pre-rendered first paint as a static image fallback) but they are work to implement and add to the build pipeline complexity.

## Performance ceiling

The performance bullet from `production/long-roadmap/03-v3.md` claimed parity within 2× of desktop. Below is the actual gap, broken down by scene type.

### Where tiny-skia-in-WASM matches desktop closely

- **Static UI with low fill rate.** A button, a panel, a few text labels. The CPU rasterizer's per-frame work is small; WASM execution overhead is negligible at this scale. Web feels indistinguishable from desktop here.
- **Small animations (sub-second).** A modal sliding in, a button hover state, a small transition. Frame budget at 60 Hz is 16 ms; web tiny-skia easily fits this for small surfaces.
- **Reactivity workloads.** Solid's signal graph is JS-bound, not raster-bound. A complex reactive update that on desktop is 0.5 ms is also 0.5–1 ms on web (small overhead from the WASM↔JS boundary, which is real but bounded).

### Where tiny-skia-in-WASM falls behind desktop, modestly

- **Medium-complexity scenes.** A panel with 50 rows, 20 visible widgets, an animated sidebar. Desktop renders in 4 ms; web in 8–10 ms. Still 60fps but with less headroom. Add input handling and the frame budget tightens.
- **Text-heavy scenes.** Glyph rasterization is hot-loop-shaped, and fontdue-in-WASM runs at roughly 60% of desktop fontdue's throughput due to less-mature SIMD support in WASM. Visible on long documents, mostly absorbed on short ones.
- **Image rendering.** A photo gallery scrolling at 60Hz on desktop is silky; in WASM, you'll see frame drops when more than ~10 images are visible simultaneously, due to compositing cost.

### Where tiny-skia-in-WASM falls behind desktop, badly

- **Large tables.** The Table primitive on desktop can scroll 10,000 rows smoothly with virtualisation. In WASM, the rasterization cost dominates at around 1,000–2,000 visible cells; beyond that, scroll jank is visible. The source material's note that "Table primitive caps row count on web" is correct — and the cap is much lower than the same primitive's desktop cap. Realistic web cap: 500–1,000 rows visible at once, with virtualisation outside that. Realistic desktop cap: 100,000+.
- **Large animated regions.** A scene where 20+% of the viewport repaints every frame. Desktop tiny-skia handles this at 60Hz on a 1080p display. WASM tiny-skia drops to 20–30Hz. CanvasKit-WebGL recovers most of this but not all — the GPU upload path costs something every frame.
- **Complex paths.** A vector illustration with thousands of path segments (a city map, a dense data visualisation). Desktop renders in ~10 ms. WASM tiny-skia is 50–100 ms. CanvasKit is 20–30 ms. Both are user-visible jank.
- **Real-time effects.** Anything reaching for blur filters, shadows on moving content, real-time mask compositing. CPU rasterization (desktop or WASM) does these slowly; CanvasKit-WebGL does them at native speeds. If the app needs these, the tiny-skia option becomes hard to defend.

### The honest summary

For static-to-medium UI, web is within 1.5–2× of desktop. For dynamic content above a moderate threshold, web is 3–5× slower. For heavy raster work, web is 5–10× slower. The "performance parity within 2×" claim is true for the hello-world demo and false for every realistic production scene.

Marketing the web target therefore has to live with one of two stances:

1. **"Performance parity for typical UI; degraded for heavy scenes"** — honest but qualified. Hard to put on a homepage hero.
2. **"Use the web target for read-only, low-complexity surfaces; reach for desktop or a real web framework for heavy production work"** — honest and product-shaped. Easier to sell because it sets expectations correctly.

Avoid: the "2× of desktop, period" framing in the source material. It will be falsified within a week of shipping.

## Specific feature limits to call out

The renderer is not the whole story. Several other things break or degrade on web in ways worth listing explicitly.

### Text shaping

`07-renderer/text-shaping.md` notes that real text shaping (rustybuzz + cosmic-text + icu_bidi) is several megabytes of code. On desktop, this is a fixed cost worth paying because the binary is one-time-installed. On web, this cost is paid per-cold-visit. If the bundle includes full international shaping, the web binary is meaningfully larger; if it ships only Latin shaping, the framework's claim of "real shaping for all scripts" is false on web.

The realistic compromise: ship Latin + Cyrillic + Greek shaping by default on web (~500 KB extra), make CJK and complex Indic scripts opt-in via a build flag that adds ~2 MB. Document the difference. Users who need universal shaping accept the larger bundle.

### Accessibility

A `<canvas>` element has no semantic structure. Screen readers see "a canvas." The text inside the canvas is invisible to assistive tech. Keyboard navigation does not work without explicit shadow-DOM mirroring.

The Flutter Web team built a "semantics tree" — a parallel hidden DOM that mirrors the visible canvas, generated from the framework's widget tree. It works partially. Screen readers can read text. Keyboard tab order works. But screen readers lag the visible state by hundreds of milliseconds, dynamic updates often don't propagate, and the parallel tree is the single largest source of perf overhead in Flutter Web.

For carbon-native, the analogous design is: AccessKit (used on desktop) generates an accessibility tree; on web, that tree gets serialised into a hidden ARIA-shaped DOM mirror alongside the canvas. The mirror updates whenever AccessKit's tree changes. This is real engineering work, not free. It is also the *only* viable path; without it, the web target fails WCAG 2.1 AA on basic compliance and is unsellable to enterprise.

Whether to do this work depends on the scope choice. Position B (playground only) can probably skip it — playgrounds are demos, not WCAG-bound surfaces, with a documented "not accessible" disclaimer. Position C cannot skip it.

### Capability honesty

Most of carbon-native's capability system has no equivalent on the web. `fs.read`? OPFS exists but is sandboxed and almost nothing like the desktop filesystem. `clipboard.read`? The browser's Async Clipboard API works but has a different permission shape. `net.http`? `fetch` works, but with CORS — the carbon-native capability model's URL allowlist semantics do not translate cleanly. `os.notification`? Browser notifications exist but require user activation and explicit permission grants.

The build either silently degrades (which makes capability declarations meaningless on web), or it errors at build time (which forces every plugin to declare a `web_behaviour`), or it runs the full capability machinery against a faked-out shim (which is more work than the value justifies).

The honest answer is: capability declarations on web mean *something different* than on desktop. The build pipeline strips capabilities the browser cannot honestly enforce, leaves the rest as "honoured by the browser's own permission system," and emits a build report that makes the strip explicit. This is uncomfortable but workable.

### SEO

Canvas-rendered apps have no SEO. Search engines see "a canvas." The static HTML is empty.

Mitigation: pre-render the first paint to a static image (or, more ambitiously, serialise the scene graph to HTML that's visually identical and ship it as the SSR fallback). This works for simple landing-page scenes; it does not work for general-purpose embed.

Position B can punt this — playground pages don't need SEO; they're documentation surfaces with their own SEO from the surrounding text. Position C has to address it.

## Where this leaves us

The web target is technically possible. The choice between tiny-skia-in-WASM (cleaner, smaller, slower-on-heavy-scenes) and canvaskit-wasm (bigger, faster, divergent-from-desktop) is a real sub-decision with real costs either way. The size envelope is meaningful but tractable for narrow scopes; it gets ugly at production-embed scale. The performance gap is much larger than the source material claims; honest marketing has to acknowledge this. Accessibility and SEO are mostly tractable for narrow scopes and difficult-to-impossible at production scale.

For Position B, all of this is fine. The trade-offs are acceptable; the playground works; we're not promising anything we can't deliver.

For Position C, the trade-offs are sharper, the engineering is harder, and the honest pitch has to acknowledge meaningful limits relative to a real web framework. "This is a render-only embed; for full web apps, use a real web framework" is a defensible message. "This competes with React" is not.

The recommendation in `scope-question.md` to lean toward Position B is partly grounded in this file: if we're going to ship at all, ship inside the envelope where the trade-offs are honest, not the envelope where we're hoping nobody benchmarks us.

## Open sub-questions

These are downstream of `scope-question.md` and the renderer call. They do not need to be settled before that call is made, but they will need to be settled before the web target ships.

1. **tiny-skia or canvaskit?** Discussed above. The architecturally-clean answer is tiny-skia; the perf-pragmatic answer is canvaskit. The call depends on Position B vs C.
2. **WebGL, WebGPU, or both?** If we ship canvaskit, WebGL is the safe target (universally supported); WebGPU is faster but Safari support is still partial as of late 2025. Position B is fine with WebGL-only; Position C may want to ship WebGPU with WebGL fallback, doubling the test matrix.
3. **WASM SIMD on or off?** WASM SIMD adds 30–50% raster perf on supporting browsers; mobile Safari support is still spotty as of 2025. Shipping with SIMD requires the build pipeline to produce two bundles (with SIMD and without) or a runtime feature-detect path.
4. **Shared array buffers / threads?** Multi-threaded WASM via SharedArrayBuffer is gated behind COOP/COEP headers, which break embeds in third-party contexts. Single-threaded WASM avoids this but loses meaningful perf on parallel raster work. The trade-off is severe for Position C; Position B can probably stay single-threaded.
5. **What's the perf benchmark suite?** Whatever envelope we publish needs to be CI-gated. The benchmarks have to be on real devices, not headless Chrome on a beefy CI runner that gives flattering numbers. Realistic envelope: a 2018-era MacBook Air, an Android Chrome on a mid-tier device. The CI cost of running web benchmarks is non-trivial.
6. **What's the end-of-life policy for browser support?** "Supports last 2 versions of evergreen browsers" is the standard answer; for canvaskit, that's mostly fine. For tiny-skia-in-WASM with SIMD, Safari support implies a longer tail.

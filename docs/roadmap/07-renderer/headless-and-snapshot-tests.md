# Headless mode and snapshot tests

This is a feature that exists almost for free given carbon-native's renderer choice — and the rare case where a constraint we accepted (CPU rasterization, see `tiny-skia-commitment.md`) becomes a practical advantage. Because tiny-skia is a pure-CPU rasterizer, the same code path that paints into the on-screen pixmap can paint into an off-screen buffer in CI with zero special handling. No GPU context needed. No display device required. No platform-specific GL/Metal/Vulkan setup. Reproducible to the byte across runs and across machines, modulo a small list of platform compositing quirks.

This file describes what headless mode and snapshot testing look like as a v1.0 deliverable, what they enable, and where the edge cases are.

## What headless mode is

A headless run of a carbon-native app is one where the app starts up, loads its bundle, runs its JS code, lays out its scene tree, and rasterizes — but instead of opening an OS window and presenting through `softbuffer`, the rasterized buffer is handed back as bytes. The application's logic doesn't know it's headless. Plugins don't know they're headless. The reactive system doesn't know.

Two API entry points cover the use cases:

- **`OffscreenWindow`** — a `Window`-shape value whose surface is a `Vec<u8>` instead of an OS swap-chain. From the JSX side, `OffscreenWindow` accepts the same children as a regular `Window`. The application can request a render at any time and receive the pixmap. This is the dev-time facility — useful for "render this to a PNG so I can see what it looks like" or "render this and feed it to the AX tree extractor."

- **`carbon-render-snapshot`** — a Rust crate that drives an `OffscreenWindow` programmatically: load this bundle, run it for N frames, capture frame N as a `Vec<u8>`, return. This is the test-harness layer. Vitest tests, integration tests, and CI snapshot diffing all sit on top.

The kernel already has 80% of this — `softbuffer` is a thin wrapper around a pixel buffer that happens to be presented to a window. Replacing the present-to-window step with a write-to-`Vec<u8>` is a constructor difference, not an architectural one.

## Why this is uniquely cheap for us

Compare what would be involved in a Tauri/Electron equivalent: you'd need a headless Chromium (CEF, Puppeteer, or similar). Headless Chromium is several hundred megabytes, requires a display server in some environments, and has different bug patterns than the headed version (CSS subpixel rendering, font fallback, etc.). Many projects that should have snapshot tests don't, because the cost of getting headless Chromium working in their CI is too high.

For Slint, Iced, Druid, and other Rust GUI frameworks: a CPU-rasterizer mode often exists but is usually treated as a fallback rather than a first-class testing tool. Documentation is thin.

For Flutter: Flutter has a "render to PNG" facility (`golden_test`) and it's the gold standard reference; we want roughly what they have, but achievable in 1–2 weeks of work because we don't have a GPU pipeline to mock.

## What the SSIM golden-bank gives us

Pixel-perfect equality of two PNGs is the wrong tolerance for snapshot tests. Anti-aliasing differences across CPU instruction sets, font hinting differences across OSes, and subpixel positioning all produce images that are visually identical but have slightly different bytes. A naive byte-equal comparison fires false positives constantly.

The right tolerance is **SSIM** (structural similarity index measure). SSIM compares two images on luminance, contrast, and structure; values approaching 1.0 mean structurally identical (regardless of small per-pixel differences); values below ~0.95 indicate genuinely different images. The `ssim2` crate or equivalent gives us this in a few lines of Rust.

The flow:

1. A test renders a bundle through `carbon-render-snapshot` and gets a pixmap.
2. The pixmap is compared against a checked-in golden PNG via SSIM.
3. If SSIM is above the threshold (default 0.98), the test passes.
4. If below, the test fails with a clear diff visualisation: the actual, the expected, and the per-pixel difference image.
5. Updating goldens uses an explicit flag (`--update-snapshots`), never silently.

This catches the regression cases that matter — a button that mysteriously moved, a font that picked the wrong fallback, a layout that's a few pixels off. It does not fire false positives on every CPU change.

## The fixed-font-set problem

Snapshot tests need a deterministic font set. If the test renders text "Hello World" and the system has Comic Sans installed but the CI runner has Roboto, the snapshot is meaningless.

Solution: **bundle a fixed font set** with the snapshot test harness, and have the harness force `fontdue` to use only that set, ignoring the system. The bundled set contains a Latin font (Inter, Roboto, or DejaVu Sans), a CJK font (Noto Sans CJK), an Arabic font (Noto Sans Arabic), and a Hebrew font (Noto Sans Hebrew). Roughly 20 MB total. The harness pins font versions; bumping a font version is a deliberate snapshot-update event.

For tests that specifically want to exercise the system-font-fallback path, the harness has an opt-out (`use_system_fonts: true`) — those tests don't pin pixel output but assert structural properties (number of glyphs, layout dimensions).

## Per-OS goldens

Despite the bundled font set, about 5% of tests will produce slightly different pixels on different OSes due to compositor differences. The harness supports per-OS golden directories (`golden/`, `golden/macos/`, `golden/windows/`, `golden/linux/`) with fallback to the platform-agnostic `golden/` if no OS-specific golden exists.

Most tests use the platform-agnostic path. The 5% that don't (commonly: tests of system-titlebar appearance, tests of system-color-scheme inheritance) live under their per-OS folder.

## What `carbon-plugin-test` gives us alongside

The mock-host harness for plugin authors (`03-plugin-system/` covers it) shares infrastructure with `carbon-render-snapshot`. A plugin author can write:

```rust
let host = TestHost::new();
host.run_bundle(include_bytes!("../tests/fixtures/clipboard-test.qbc.zst"));
host.invoke_command("carbon-clipboard::read");
let pixmap = host.render_offscreen();
// assert against golden
```

The harness is one Cargo crate; both component-level snapshot tests (a plugin's UI surface) and full-app E2E tests (a complete bundled app) use it. Cross-references `10-devtools-and-testing/golden-image-tests.md`, which is the test-author-facing API; this file is the *kernel-side mechanism* enabling that API.

## What we're committing to in v1.0

- `OffscreenWindow` API exposed from carbon-mini.
- `carbon-render-snapshot` crate (S effort, about a week).
- SSIM-based comparison with sensible defaults (0.98 threshold).
- Bundled fixed-font set including Latin, CJK, Arabic, Hebrew (so apps in non-English markets get tested too).
- Per-OS golden override mechanism.
- A `--update-snapshots` flag in the test runner that updates the golden files (with a CI guard refusing to merge a PR that changed snapshots without the developer explicitly approving).

## What we're deferring

- **Animation snapshot tests** — capturing frames N=0, 5, 10, 20 of an animation and SSIM-diffing the sequence. Useful but adds harness complexity. v1.1 territory.
- **AX-tree snapshot tests** — assert that the AccessKit tree has the expected structure. Depends on `accesskit-strategy.md` landing first. v1.1.
- **Cross-resolution snapshot tests** — render the same scene at 1×, 2×, 3× and compare. The scenes-look-right-at-high-DPI question. Probably v1.x.
- **Network-fixture tests** — record HTTP responses and replay deterministically. The test harness for the `carbon-net` plugin owns this; not the kernel's job.

## What this enables

Once shipped, every PR can run a snapshot suite that catches:

- Layout regressions (a stack flipped to a row, a margin changed, a padding broke).
- Paint regressions (a colour shifted, an antialiasing changed, a shadow disappeared).
- Text-shaping regressions (a CJK character renders as tofu, an RTL line lays out left-to-right, a ligature breaks).
- Accessibility regressions (once the AX-tree side lands).

That's the value proposition: **carbon-native gets reliable visual-regression CI for free**, because we chose a CPU rasterizer. This is the rare upside of a constraint that mostly costs us; it's worth taking advantage of in v1.0.

## Open sub-questions

1. **Fixed-font-set composition.** Inter or Roboto for Latin? Noto for CJK is uncontroversial; same for Arabic/Hebrew. But Vietnamese / Thai / Devanagari — do we bundle Noto for those too, or accept that those scripts get tested against the system?
2. **Where do golden files live in the repo?** `tests/golden/` per project? A separate git-LFS repo? Putting binary PNG files in git history bloats clone size; LFS is a cost. Probably tests/golden/ for v1.0; revisit if real apps have hundreds of goldens.
3. **What's the SSIM threshold default?** 0.98 is conservative; 0.95 is more permissive. Real apps' goldens will tune this empirically. Worth watching adoption to see what the working default lands at.
4. **Animation testing — when?** Probably v1.1 if there's demand, never if not. Animation snapshots are inherently flakier.
5. **Snapshot updating discipline.** Is `--update-snapshots` required to be paired with a code change that explains why? Tests-by-themselves-update is a regression-leak; tests-can't-update-without-pairing-PR is annoying. Probably "yes by convention, no by enforcement."

# Golden-image tests (SSIM-based snapshot bank)

For a custom renderer, golden-image testing is non-negotiable. There is no other reliable way to catch "the close button moved 2 pixels" or "the hover state's gradient is now slightly wrong" or "the focus ring stopped drawing on Linux." Unit tests catch logic bugs; component tests catch tree-shape bugs; only golden-image tests catch *paint* bugs, and paint bugs are most of what users complain about when a UI starts feeling wrong.

This file describes the v1.0 golden-image story. The runner integration (which Vitest matchers expose `toMatchGolden`) is in `vitest-integration.md`. The headless rendering primitive (`OffscreenWindow`, the deterministic CPU surface) is in `07-renderer/headless-and-snapshot-tests.md`. This file is about the golden-bank infrastructure: how renders become PNGs, how PNGs are compared, where the goldens live, what to do when they fail, and what makes the whole thing free given that we already chose a CPU rasterizer.

## Why this is essentially free for us

Carbon-native already paid the bills that make golden-image testing easy. Three decisions in the rest of the roadmap cash out here:

**The CPU rasterizer (`07-renderer/`).** GPU-rasterized frameworks have to do golden-image testing the hard way: render to an offscreen GPU surface, read the pixels back across the CPU/GPU boundary, deal with driver differences across vendors, deal with anti-aliasing variation between GPUs, deal with the fact that the same shader produces slightly different output on integrated graphics vs discrete graphics. Flutter's golden-image story is famously a lot of work, partly for this reason. Carbon-native uses tiny-skia, which is a CPU rasterizer; the same shader produces bit-identical output on every CPU. Render to a `Pixmap`, write the bytes as a PNG, done. No GPU involvement, no driver variance, no headless-display setup, no display server required. Tests run in CI containers without Xvfb. They run faster than the actual app.

**The bytecode-loaded JS path (`05-build-pipeline/`).** JS startup is deterministic. No JIT warmup variance. No "the test was slower because V8 hadn't optimised yet." Every test starts from the same cold-cold state.

**Solid's compile-time output.** Solid's reactive primitives compile to direct property writes; there's no virtual-DOM diff with timing-dependent ordering. A given input produces the same scene graph in the same order every time.

The free-ness is the load-bearing argument. We're not paying a Flutter-shape engineering bill to ship golden-image tests; we're paying maybe 2-3 weeks of work to wire up SSIM comparison and the goldens-on-disk plumbing, and the deterministic-renderer property is something we got because of decisions made elsewhere. This is the kind of thing that makes a development decision look obvious in retrospect: ship golden-image tests as a v1.0 commitment, because we already paid the price.

## How a test looks

```ts
import { render, toMatchGolden } from "@carbon/testing";

test("settings panel renders correctly", async () => {
  const surface = await render(<SettingsPanel theme="dark" />, {
    width: 480,
    height: 320,
  });
  await expect(surface).toMatchGolden("settings-panel-dark");
});
```

The `render` function boots the framework, mounts the component, runs layout, paints, and returns a `Surface` handle (a wrapper around a `Pixmap`). `toMatchGolden` is the matcher; it reads `__golden__/settings-panel-dark.<platform>.png` and compares.

What "compares" means is the next subsection.

## SSIM, not pixel equality

Pixel-equality is wrong for our domain. Sub-pixel font rendering produces tiny differences across runs even on the same machine if any state is non-deterministic. Anti-aliased edges are inherently fuzzy at the boundary. A 1-pixel shadow with 50% alpha can vary by ±1 in the alpha channel due to rounding. None of these are visible to a human; all of them break a pixel-equality test.

The fix is **structural similarity (SSIM)** comparison. SSIM is a perceptual metric that compares two images on a window-by-window basis, computing luminance, contrast, and structure similarity. The output is a scalar in [0, 1]; 1 is identical, values close to 1 are perceptually identical to a human, values below ~0.95 are noticeably different.

For our matcher, SSIM ≥ 0.999 passes; below that fails. The threshold is tunable per test (`toMatchGolden("name", { ssim: 0.998 })` for tests that have inherently-fuzzy content like animations).

The Rust ecosystem has a few SSIM crates; `dssim-core` is the maintained one (used by `imagemagick`'s SSIM mode and various image-similarity libraries). It's about 60 KB of code and runs at sub-millisecond speeds for our typical test sizes (320×240 to 1920×1080).

## When goldens fail

A failed golden test is a developer event, not a CI event. Three cases:

**Case 1: the developer changed a component intentionally.** The golden is now wrong; the new render is right. The developer runs `vitest --update` (or `carbon test --update-goldens`), the new PNG replaces the old one, the next run passes. The PR diff shows both the code change and the binary diff of the PNG; reviewers can see what changed visually by checking out the PR and looking at the file.

**Case 2: the developer didn't change the component, but a render is now different.** This is a regression. Maybe a layout subtree changed unexpectedly. Maybe a font metric drifted. The runner outputs a side-by-side diff PNG (`__golden__/_diff/settings-panel-dark.<platform>.diff.png`) showing where the differences are. The developer investigates.

**Case 3: the test passes locally but fails in CI.** This is the painful case. Common causes: different fonts on the CI runner than locally, different OS-level rendering settings, randomness leaking through (`Math.random` not seeded in tests), time leaking through (`Date.now` not mocked). Each of these is a determinism bug; the fix is to plug the leak. We document the common ones explicitly in the testing guide.

## The bundled fixed font set

Cross-platform fonts are the #1 source of false positives. macOS has San Francisco; Windows has Segoe UI; Linux has whatever the distro picked. Without a fixed font set, "the same component renders identically across OS" is impossible by construction.

The fix is to bundle a fixed font set with the test infrastructure. The set is:

- **Inter** — a free body-text font with extensive language coverage. Default for everything that doesn't specify a font.
- **Noto Sans** — Google's family with broad script coverage (Latin, Greek, Cyrillic, CJK basics, Arabic, Hebrew, Indic scripts). Used as fallback for non-Latin text.
- **JetBrains Mono** — for monospaced contexts (code, tabular data).
- **A symbol font** for icon glyphs that weren't covered by emoji-shaped icons.

The fonts ship in the test package (`@carbon/testing`); they live in the test process at known paths. When the test environment boots, system font fallback is *force-disabled* — the renderer is configured to use only the bundled fonts. A glyph the bundled fonts don't have renders as the standard "missing glyph" box, which is itself stable across platforms.

This is the same approach Flutter takes (Flutter ships Roboto + Noto + a few others; goldens bundle the renderer + fonts together). It is the right answer.

The total size of the bundled fonts is around 8-12 MB depending on which Noto subsets are included. That's only paid in the test environment, not in production builds.

## Per-OS goldens for the 5%

The bulk of components render identically across OS once fonts are pinned. About 95% of tests have one PNG per test, no per-OS variation needed.

The remaining 5% involves things genuinely different across OS: native OS controls if any are exposed (likely none for v1; we render everything ourselves), font hinting at small sizes (some OSes apply hinting differently even with the same font), text shaping edge cases (CJK rendering varies in subtle ways even with identical fonts), system-level color management (some OSes apply gamma correction that affects exported PNGs, though we should be able to control this).

For these, the goldens are per-OS: `__golden__/test-name.macos.png`, `__golden__/test-name.linux.png`, `__golden__/test-name.windows.png`. The matcher picks the right one based on the platform the test is running on. CI runs the test on each platform; the maintainer updates the per-OS goldens when behaviour intentionally changes.

The opt-in is per-test:

```ts
await expect(surface).toMatchGolden("cjk-rendering", { perOS: true });
```

Default is single-PNG. Tests that hit the per-OS variation flip the flag.

## Where goldens live

Goldens live next to the test file in a `__golden__/` subdirectory:

```
src/
├─ components/
│  ├─ SettingsPanel.tsx
│  ├─ SettingsPanel.test.tsx
│  └─ __golden__/
│     ├─ settings-panel-dark.png
│     └─ settings-panel-light.png
```

They're committed to the repo. PRs that change rendering produce binary-file diffs in the PR; reviewers can check the rendered output as part of normal review. GitHub renders PNG diffs side-by-side automatically.

For projects with hundreds of goldens, the binary churn in git history can become large. Mitigation: Git LFS support is supported (and documented) but not required by default. Most projects below ~500 goldens don't need it.

## E2E goldens vs component-level goldens

There are two scales at which golden-image tests run.

**Component-level**: render a single component in isolation, diff. Fast (a few milliseconds per test). The bulk of goldens.

**E2E-level**: spawn a real `carbon-mini.exe`, drive it through the inspector protocol, take a screenshot of the actual window content (or an `OffscreenWindow` surface), diff. Slower (a few hundred milliseconds per test). Used sparingly, for scenarios that can't be tested at component level — multi-window interactions, real plugin calls, OS-level focus behaviour.

The E2E driver is the same one that powers regular E2E tests (`vitest-integration.md`'s E2E layer); the screenshot-and-diff matcher is the same one used at component level. The two layers share infrastructure.

## Animation, time, and randomness

Three classes of non-determinism that have bitten every framework that does golden testing:

**Time**: `Date.now()`, `performance.now()`, animation frame timing. Mocked in the test environment. The framework's `effect.frame` and animation primitives have a "test mode" where they're driven by an explicit clock, not the real wall clock. Tests that need to test mid-animation pick a frame, advance the clock to that frame, and snapshot.

**Randomness**: `Math.random()` is intercepted in the test environment and seeded to a fixed value per test (or per test file, whichever is more useful). Components that genuinely randomise (a "shuffle these" feature, a particle effect) need to use a project-provided RNG that takes a seed.

**Animation**: animations don't auto-play in the test environment. They're at frame 0 unless the test explicitly advances. This avoids "the snapshot was taken halfway through a fade-in" false positives.

These are framework-level commitments, not testing-only patches. The framework's `requestAnimationFrame` equivalent has a test-mode hook from day one. Better to plumb it through correctly than to slap workarounds on later.

## Font fallback and complex scripts

The bundled font set covers most scripts well, but there are edges. A test that renders "한국어" (Korean Hangul) goes through Noto Sans CJK; a test that renders "हिन्दी" (Hindi Devanagari) goes through Noto Sans Devanagari; a test that renders "العربية" (Arabic) goes through Noto Sans Arabic with the right shaping engine.

Real text shaping (`07-renderer/text-shaping.md`) has to ship before complex-script goldens can be reliable. v1.0 shaping is bare-bones (Latin only); complex-script goldens are v1.x. This is documented in the testing guide so users don't try to build CJK-heavy app coverage before the renderer can support it.

## CI integration

Golden tests run in the standard test suite. CI runs on macOS arm64, Linux x86_64, Linux arm64, Windows x86_64. Per-OS goldens are checked on the matching platform; the same-everywhere goldens are checked on whichever platform runs first (Linux x86_64 typically).

When goldens drift (intentionally), the developer commits the new PNGs in the same PR as the code change. CI fails if a golden mismatch isn't accompanied by a corresponding PNG update — there's a sanity check that catches "test output changed but no PNG changed in the diff."

The runner outputs a CI-friendly summary: "3 goldens failed, 2 are diff PNGs at .../diff/, 1 is missing entirely." Diff PNGs uploaded as CI artifacts so reviewers can fetch them without re-running.

## What this catches and what it doesn't

Golden-image tests catch: layout regressions, paint regressions, font/text-shaping regressions, color regressions, animation-at-fixed-frame regressions, focus-ring/hover-state regressions, accessibility-tree visualisation regressions (if exported as part of the snapshot).

Golden-image tests don't catch: behavioural regressions (the button looks right but doesn't do anything), animation-timing regressions (the animation finishes correctly but takes the wrong number of frames), perf regressions (the render takes 10× as long but produces the same output), cross-component interaction bugs that don't surface in any single component's render, accessibility behaviour that isn't visible in pixels.

The other test layers (unit, component, E2E, perf benchmarks, accessibility audits) catch the rest. Goldens are not a complete test strategy; they're one layer of several.

## Effort

Per the triage synthesis (TEST-1), 4 weeks for the headless mode + SSIM golden-bank work. Phasing:

- Week 1: `OffscreenWindow` API in the kernel (`07-renderer/headless-and-snapshot-tests.md`), pixel-buffer extraction, PNG export.
- Week 2: SSIM matcher integration with Vitest. `toMatchGolden` matcher works on a basic test.
- Week 3: bundled fonts, font fallback disablement in test mode, time/random determinism plumbing.
- Week 4: per-OS goldens, CI integration, docs, the diff PNG output on failure.

This estimate assumes the renderer's headless mode and the deterministic time/random plumbing are also being built in parallel by the renderer team; if those slip, this slips.

## Cross-references

This file connects to:

- **`07-renderer/headless-and-snapshot-tests.md`** — the headless render primitive that produces the pixmap. Without it, golden-image tests have nothing to snapshot.
- **`vitest-integration.md`** — where the `toMatchGolden` matcher is registered.
- **`08-framework-layer/`** — where the test-mode hooks for time/random/animation are integrated into the framework.
- **`07-renderer/text-shaping.md`** — complex-script goldens depend on real text shaping.
- **`16-performance-baselines/`** — perf regression tests are a sibling to paint regression tests; they share infrastructure.
- **`02-binary-size-and-cold-start/`** — the binary-size CI gate is a sibling check; it lives in 16 but its shape is similar.

## Open sub-questions

1. **Diff threshold tuning.** SSIM ≥ 0.999 is a starting default; some tests will need looser thresholds (anti-aliased thin lines have inherent fuzziness) and some will benefit from tighter (a fixed-point pixel-perfect render). v1.0: fixed threshold; v1.x: per-test override is built in but rarely used.
2. **PNG vs WebP for goldens.** PNG is universal but bigger. WebP would save 30-50% on golden file sizes. Not worth the complexity at v1.0; revisit if golden file sizes become a real cost.
3. **Color management.** sRGB everywhere, force-disabled OS-level color management in the test pipeline. Wide-gamut display goldens are out of scope until the renderer supports color spaces broadly.
4. **HiDPI / DPR**. Goldens are taken at 1× by default. Tests that explicitly target HiDPI rendering can opt in. Per-DPR goldens are per-test, like per-OS.
5. **What happens when the bundled font set updates?** New version of Inter ships, all goldens that use Inter need refreshing. Either we pin font versions strictly (one bump per minor release) or we provide a `--regenerate-all-goldens` escape hatch (with strong warnings). Probably both.
6. **Storybook integration.** Some teams use Storybook for component galleries; integrating golden-image-on-storybook-stories is a v1.x feature if there's demand.
7. **Visual-regression-as-a-service (Chromatic, Percy)?** External services for golden-image hosting. Out of scope for v1.0; the local goldens-in-repo approach handles the common case.

These can wait. The infrastructure above is the v1.0 commitment.

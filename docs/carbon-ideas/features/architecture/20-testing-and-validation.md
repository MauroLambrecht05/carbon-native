# 20 — Testing and Validation

Tests are the only thing that lets a framework be both fast and trustworthy. The test strategy must cover the layers that interact most painfully: GPU output, plugin boundaries, IPC determinism, scheduler ordering.

---

## D-190 — Render snapshot tests

**Decision.** Pixel-perfect or tolerant?

**Options.** Bit-exact pixel comparison; tolerance with hash; perceptual diff (SSIM).

**Deep dive.**

GPU outputs are not bit-exact across drivers, OS versions, or even consecutive runs (denormals, fast-math, vendor-specific blending). Bit-exact comparison fails on noise. Perceptual diff (SSIM, dssim) is the right approach: a tolerance threshold catches real regressions while ignoring noise.

Maintain a "golden bank" of reference renders; CI compares each PR's renders against the bank with a per-image SSIM threshold. Tooling regenerates the bank after intentional changes.

**Verdict.** **Pixel-diff with tolerance + SSIM; golden bank in CI.**

**Confidence.** High. **Rank.** ★★★

---

## D-191 — GPU CI

**Decision.** Run renders on real GPU or CPU rasterizer?

**Options.** Real GPU on cloud runners; Skia CPU backend; software rendering.

**Deep dive.**

Real GPUs in CI are expensive and unreliable (driver versions vary, headless setups are flaky). Skia CPU backend produces deterministic output that approximates the GPU result; perfect for regression testing.

Hybrid: CPU for the bulk of CI; one nightly run on a real GPU per supported OS to catch driver-specific bugs.

**Verdict.** **CPU rasterizer for PR CI; nightly real-GPU runs.**

**Confidence.** Medium. **Rank.** ★★★

---

## D-192 — Plugin test harness

**Decision.** Mock host or real host for plugin tests?

**Options.** In-process mock host (`carbon-plugin-test`); full real host; both.

**Deep dive.**

A real host in tests is slow (engine boot, GPU init, IPC setup). A mock host implements the SDK's expected interface, lets the plugin run as a normal `cargo test` target. The plugin author writes test cases against expected host calls; the mock asserts.

The mock host is the primary; integration tests against the real host are slower but exist for end-to-end validation.

**Verdict.** **In-process mock host as primary; real-host integration tests as secondary.**

**Confidence.** High. **Rank.** ★★★

---

## D-193 — Property tests

**Decision.** Use property-based testing for which subsystems?

**Options.** None; only IPC codecs; broad (everywhere structured input matters).

**Deep dive.**

Property tests (`proptest`, `quickcheck`) generate random inputs and check invariants. Most useful where the input space is structured: IPC codecs (round-trip), scheduler (commutativity of independent updates), reactive graph (memoization correctness), parser (no panic on any byte sequence).

Run with a fixed seed in CI for reproducibility; expand the seed corpus when bugs are found.

**Verdict.** **proptest for IPC codecs, scheduler, reactive graph; fuzzing for parsers.**

**Confidence.** High. **Rank.** ★★

---

## D-194 — End-to-end testing

**Decision.** Build a Playwright-equivalent for Carbon, or skip?

**Options.** None; use CDP-compatible Playwright (limited); custom E2E framework.

**Deep dive.**

E2E tests are valuable but expensive to maintain. For Carbon, the right scope is a small custom framework that drives the runtime via the devtools wire format (D-152): launch the app, send synthetic events, query scene-graph state, assert. This is much smaller than Playwright but covers the relevant axis.

CDP-compatible Playwright works once the CDP shim ships (D-152 v2); useful for cross-tool familiarity.

**Verdict.** **Custom small E2E framework v1; Playwright via CDP shim v2.**

**Confidence.** Medium. **Rank.** ★★

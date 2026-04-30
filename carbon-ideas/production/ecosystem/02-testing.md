# Testing Infrastructure

## Why this is Tier 0

A framework that can't be tested won't be adopted. React's adoption owes more to Jest + Testing Library than people credit; Flutter's `flutter test` with golden images is one of the most-cited reasons teams pick it over React Native. Carbon has a unique constraint: **jsdom is meaningless here.** There is no DOM. Snapshotting `outerHTML` is not an option. The story has to be designed from the scene graph up.

## Pillar location

New top-level folder: `testing/`.

```
testing/
├─ runner/      # vitest adapter, owns the test process
├─ component/   # mount(), query helpers, fire user events
├─ golden/      # Skia → PNG snapshot + perceptual diff
├─ ffi-mock/    # plugin mocking layer
└─ e2e/         # spawns engine, drives via devtools protocol
```

## Recommendation: build *on top of* Vitest, do not fork

Bun and Deno wrote their own test runners — justified for them because they ship a runtime; Carbon does not. Vitest already solves parallelism, watch mode, coverage, IDE integration, and ESM. Carbon contributes:

1. A **custom environment** (`@carbon/testing/environment`) that boots a headless Char + an in-process Skia surface backed by CPU rasterisation (no GPU in CI). This replaces jsdom.
2. A **transformer** that runs the DSL Babel pass before Vitest sees the file — `native fn` etc. need to lower in tests too, otherwise tests run against a different code path than production. Same mistake `babel-jest` users hit when they forget to mirror prod transforms.
3. **Custom matchers**: `toHaveSceneNode`, `toMatchGolden`, `toHaveCalledNative`, `toBeReactivelyConsistent`.

## Component testing API

Mirror Testing Library's philosophy but speak scene-graph instead of DOM:

```ts
import { mount, fireGesture, screen } from "@carbon/testing/component";

test("counter increments on tap", async () => {
  mount(<Counter />);
  expect(screen.getByText("0")).toBeVisible();
  await fireGesture.tap(screen.getByRole("button", { name: "+" }));
  expect(screen.getByText("1")).toBeVisible();
});
```

`getByRole` works because the a11y pillar (doc 06) gives every node a role. The test API and the screen-reader API converge — a happy accident worth designing for.

## Golden-image testing

Non-negotiable for a custom renderer.

1. Render to a deterministic CPU Skia surface (fonts pinned, time mocked, randomness seeded).
2. Hash the resulting pixels.
3. Compare against `__golden__/<test>.<platform>.png`.
4. On mismatch: emit a perceptual diff (SSIM, not pixel-equality — sub-pixel font rendering is a real problem) and fail.

Cross-platform fonts will be the #1 source of false positives. **Bundle a fixed font set for tests** (Inter + Noto + a fallback symbol font), force-disable system font fallback, and run goldens per-OS in CI. Flutter does this and it is the right answer.

## Plugin / FFI mocking

```ts
import { mockPlugin } from "@carbon/testing/ffi-mock";

mockPlugin("sysinfo", {
  cpu: () => 42,                       // native fn
  on: { "cpu-changed": fakeChannel() } // native signal
});
```

The mock honours the same `plugin.toml` types the type-gen consumes, so a typo fails compile. Internally swaps the runtime's `invoke` for a mock dispatcher; no Rust ever loads.

## E2E

Spawns a real engine in a child process, attaches via the devtools protocol (doc 01), drives gestures, asserts on scene-graph state. Playwright comparisons end here — Playwright needs a browser; Carbon E2E needs the engine. Sharing the protocol with devtools makes this nearly free.

## CI matrix

- OS: macOS arm64, Linux x86_64/arm64, Windows x86_64. Goldens per OS.
- Node LTS only.
- One Rust + one Zig plugin template build per CI run, to catch SDK regressions early.
- Reactivity fuzzing: property-based test suite that constructs random signal graphs and asserts glitch-freedom and termination. Solid had bugs here for years; pre-empt them.

## v1 vs later

**v1:** runner + environment, component API, goldens on macOS+Linux, plugin mocks, basic E2E.
**Later:** Windows goldens, AX-tree assertions, perceptual baseline drift reports, codegen ("record interactions → emit test").

## Risks & dependencies

- Determinism is hard. Time, randomness, animation, font fallback, GPU vs CPU — all have bitten Flutter. Address each explicitly; don't paper over with retries.
- Vitest coupling — if Vitest changes its environment API again (it has, twice), the cost is real. Pin majors, contribute upstream.
- Depends on: framework reactivity (01), a11y roles (06), DSL transformer (03), plugin signing (08).

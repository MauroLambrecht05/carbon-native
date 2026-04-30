# carbon-term Benchmark Results

**Date:** 2026-04-28 20:11
**Platform:** Microsoft Windows NT 10.0.26200.0
**CPU:** AMD Ryzen 7 5825U with Radeon Graphics         
**Runtime:** `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\runtimes\term\target\release\carbon-term.exe`
**Bundle:** `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\examples\term-counter\dist\bundle.js`

---

## Benchmark 1: Cold Start

Time from process spawn to first ANSI frame on stdout, measured via
`[carbon-term-timing] phase=first_paint` on stderr (`CARBON_TERM_TIMING=1`).

| Metric | Value |
|--------|-------|
| Runs   | 5 |
| Median | 6.72 ms |
| Min    | 6.56 ms |
| Max    | 7.89 ms |

Raw samples (ms): 6.78, 6.56, 6.61, 7.89, 6.72

---

## Benchmark 2: Re-render Latency

The runtime's timing probes measure internal phases (args_resolved â†’
host_imports_registered â†’ bundle_evaluated â†’ first_paint â†’ ready).
Full end-to-end latency from a key event to the next repaint depends on the
JS event loop tick and Taffy relayout; the table below shows the
`ready - first_paint` delta as a proxy for post-first-frame overhead.

| Metric | Value |
|--------|-------|
| Estimated overhead (median) | 0.0299999999999994 ms |

> Note: For precise useInputâ†’repaint latency, instrument the JS bundle with
> `performance.now()` around the `useInput` callback and `__ct_request_paint`.

---

## Benchmark 3: Complex Layout

100 nested Box nodes each containing 5 Text children (500 text nodes total).
Measures Taffy layout computation + ANSI painter time per frame.

| Metric | Value |
|--------|-------|
| Nodes  | 600 (100 Box + 500 Text + 1 root) |
| Median render (layoutâ†’first_paint) | 0.5 ms |

Raw samples (ms): 0.5, 0.59, 0.5

---

## Notes

- All timings include Rust process startup + QuickJS initialisation.
- The runtime uses `crossterm` alt-screen + raw mode; ANSI output goes to
  stdout in a single `write_all` per frame (one syscall).
- `CARBON_TERM_QUIET=1` suppresses JS `console.log` so stderr only contains
  timing lines.
- HMR reload timing is not included here; the `--dev` watcher polls at 100 ms
  and the reload itself is a full re-eval of the bundle.

## Known Gaps

- Ink API coverage: `useFocus` (multi-component focus manager), `useStdin`
  (raw byte stream), `ink-spinner`, `ink-select-input`, `ink-text-input`
  are stubbed â€” see `packages/carbon-vite-plugin-ink-shim/src/index.js`.
- `setTimeout`/`setInterval` are no-op stubs; timer callbacks never fire.
- Mouse events are not surfaced (opt-in crossterm feature, not enabled).

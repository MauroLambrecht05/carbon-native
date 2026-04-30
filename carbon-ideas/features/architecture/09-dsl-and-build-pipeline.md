# 09 — DSL and Build Pipeline

The DSL is the developer's daily surface. The build pipeline is what runs every time they save. Both shape iteration speed more than any runtime optimization can.

---

## D-080 — DSL transform implementation

**Decision.** Babel plugin, SWC plugin, or custom parser fork?

**Options.**
- **Babel plugin** (current).
- **SWC plugin** (Rust, faster).
- **Custom parser** (full control, full cost).

**Tradeoff matrix.**

| Option | Speed | Ecosystem | Plugin API stability | Maintenance |
|---|---|---|---|---|
| Babel | 0 | ++ | ++ | + |
| SWC | ++ | + | 0 (still evolving) | 0 |
| Custom | n/a | −− | n/a | −− |

**Deep dive.**

Babel is the slow-but-friendly option: AST transforms in JS, mature plugin API, debuggable, fits naturally into existing toolchains. SWC is the fast-but-changing option: AST transforms in Rust, plugin API still in flux, parses ~20× faster on cold workloads.

For Carbon's eight DSL constructs (`native fn`, `native signal`, `draw`, `on`, `@needs`, `using`, `worker fn`, `asset`), the per-file transform cost is low; what matters is iteration speed across the whole project. SWC wins on bulk; Babel wins on debug ergonomics.

The pragmatic path: ship the Babel plugin (already designed in `DSL/`) for v1; port to SWC plugin for v2 when the SWC plugin API stabilises. The two implementations can share fixtures (`__fixtures__/input.tsx → expected.js`) so behaviour stays equivalent.

**Verdict.** **Babel v1, SWC v2.**

**Confidence.** High. **Rank.** ★★★

---

## D-081 — Bundler

**Decision.** Which bundler for the TypeScript app code?

**Options.** esbuild; swc bundler; rolldown; Bun bundler; Vite (in dev only); rollup.

**Tradeoff matrix.**

| Option | Speed | Maturity | Tree-shake quality | Plugin ecosystem |
|---|---|---|---|---|
| esbuild | ++ | ++ | + | + |
| swc | ++ | + | + | + |
| rolldown | +++ | 0 | ++ | 0 (rollup-compat) |
| Bun bundler | ++ | + | + | 0 |
| Vite | + (uses esbuild + rollup) | ++ | ++ | ++ |
| rollup | 0 | ++ | ++ | ++ |

**Deep dive.**

esbuild is the proven choice: 100 MB/s of TS through the bundler, mature, good tree-shaking. The CLI and API are stable. The cost is JS-implemented plugins (slower than native).

rolldown is rollup's Rust port; tree-shaking is best-in-class, perf rivals esbuild, but pre-1.0 in 2026. Bun's bundler is comparable to esbuild and ships with the Bun toolchain.

For Carbon's release build, esbuild is the right choice now; track rolldown for 2027 swap.

**Verdict.** **esbuild for app, Cargo for host. Track rolldown.**

**Confidence.** High. **Rank.** ★★★

---

## D-082 — Dev server

**Decision.** Custom dev server or off-the-shelf?

**Options.** Custom (`carbon dev`) on top of esbuild; Vite; Webpack; Rspack.

**Deep dive.**

A vanilla web dev server doesn't fit: Carbon doesn't serve HTTP to a browser; it bundles to a bytecode artefact loaded by the host. The dev server's job is (1) watch source, (2) re-transform DSL, (3) re-bundle, (4) emit bytecode, (5) signal the host to swap.

Vite-style HMR doesn't apply directly (Vite serves browser modules); the relevant primitives — file watch, fast bundle, in-memory output — can be reused as a library. The custom `carbon dev` orchestrator sits on top of esbuild's incremental API plus the DSL plugin plus a host-side IPC channel that signals reload.

**Verdict.** **Custom `carbon dev` on top of esbuild; reuse Vite ideas, not Vite itself.**

**Confidence.** High. **Rank.** ★★

---

## D-083 — HMR design

**Decision.** Module-level reload or reactivity-aware preservation?

**Options.** Whole-app restart; module-level swap (Vite-style); reactivity-aware (state-preserving).

**Deep dive.**

Module-level swap saves time over restart but loses UI state: scroll position, expanded panels, in-flight requests. Reactivity-aware swap exploits the structure of fine-grained signals: when a component body changes, the framework can replace the function while preserving the signal subscriptions and DOM-equivalent (scene-graph) attachments. State stays.

The mechanism: the DSL emits a structural hash per component (signal subscriptions, prop shape). On reload, if the hash matches, the framework reuses the existing reactive node and swaps function bodies. If the hash differs, it falls back to module-level swap, which is the next-best.

This is one of Carbon's underrated dev-loop differentiators. It costs maybe two engineer-weeks to implement on top of the custom JSX runtime (D-051 already commits to fine-grained signals), and it transforms the perceived iteration speed.

**Verdict.** **Reactivity-aware HMR; module-level fallback; full reload last resort.**

**Confidence.** Medium. **Rank.** ★★★

---

## D-084 — Source map strategy

**Decision.** Sidecar maps, inline, or none in production?

**Options.** Inline (in bytecode); sidecar (separate file); off (release); end-to-end through FFI for crash dumps.

**Deep dive.**

Source maps cost binary size (10–30% inflation if inline). In dev, they're essential. In production, they're useful for crash reports but exposing them to end users may reveal IP.

The standard split: ship sidecar maps in dev builds; in release, generate maps but upload them to a symbol server (matching the binary's build ID), strip from the shipped artefact. Crash reports include the build ID; the symbolicator looks up the matching map.

Carbon's twist: crashes can originate in JS, in the bridge, or in Rust. The source map needs to thread through the FFI boundary so a stack trace from Rust frames mixed with JS frames symbolises correctly. Doable; needs explicit design in the error type (D-162).

**Verdict.** **Sidecar in dev; release maps uploaded to symbol server, stripped from ship; FFI-aware unification.**

**Confidence.** Medium. **Rank.** ★★★

---

## D-085 — TypeScript type checking

**Decision.** Run tsc continuously or on-demand?

**Options.** tsc daemon in dev; CI-only; off entirely.

**Deep dive.**

tsc is slow (3–10 s for a typical Carbon app's worth of files in cold mode; ~500 ms incremental). Running it on every save adds latency to the iteration loop. Three placements:

1. **In the editor only** (rely on the IDE's tsserver). Fast for the developer but missed errors land in CI.
2. **Daemon in `carbon dev`** (started once, incremental on save). Adds 200–500 ms to the inner loop.
3. **CI only** (full check on push). Slow feedback for the developer.

Best practice: run tsc-as-daemon in dev, gate releases on a clean tsc run in CI. The daemon's incremental cost is amortised; the developer sees errors within ~500 ms of save, in the same terminal as their bundle output.

**Verdict.** **tsc daemon in `carbon dev`, CI gate on clean.**

**Confidence.** High. **Rank.** ★★

---

## D-086 — Package manager

**Decision.** npm, yarn, pnpm, or Bun?

**Options.** npm; yarn; pnpm; Bun; Deno.

**Deep dive.**

For a Carbon app's `package.json`:

- **npm**: slow install, hoisting issues, but ubiquitous.
- **yarn (classic / berry)**: faster install (classic), strict hoisting (berry); ecosystem split.
- **pnpm**: content-addressed store, no hoisting, fastest install, lockfile is canonical.
- **Bun**: fastest install today (~10× pnpm), lockfile compatible with npm, runtime tied.

Carbon's tooling story already targets Bun (D-082); using Bun's package manager is consistent. pnpm is the safe default if Bun's package manager has compatibility gaps with niche npm packages.

**Verdict.** **pnpm with workspace pinning, but Bun is the preferred runtime; document either.**

**Confidence.** High. **Rank.** ★

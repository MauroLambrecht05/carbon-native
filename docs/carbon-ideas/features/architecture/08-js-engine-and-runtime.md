# 08 — JS Engine and Runtime

The JS engine choice is the single most invasive runtime decision: it touches binary size, cold start, frame budget, security surface, and every line of bridge code. Once committed, switching is a major version event.

---

## D-070 — JS engine

**Decision.** Which JavaScript engine?

**Options.**
- **rQuickJS** (QuickJS-NG bindings).
- **Hermes** (Meta; AOT bytecode, no JIT).
- **Boa** (pure-Rust interpreter).
- **V8 isolate** (Chromium's engine).
- **JavaScriptCore** (Apple's; tier-1 JIT).
- **SpiderMonkey** (Mozilla; embeddable but heavy).

**Tradeoff matrix.**

| Option | Cold start | Steady-state perf | Binary size | Attack surface | JIT? | Maturity |
|---|---|---|---|---|---|---|
| rQuickJS | ++ (<5 ms) | 0 (1×) | ++ (~700 KB) | ++ | No | + |
| Hermes | + (~15 ms) | + (2–4×) | + (~2 MB) | + | AOT only | ++ |
| Boa | + | −− (0.5×) | 0 | + | No | 0 |
| V8 | −− (50–80 ms) | ++ (10–20×) | −− (~12 MB) | −− | Yes | ++ |
| JSC | −− | ++ | −− (~25 MB) | −− | Yes | ++ |
| SpiderMonkey | −− | ++ | −− | −− | Yes | + |

**Deep dive.**

The honest framing: in Carbon, JS is a *coordination* language. The hot path — signals, scene graph, layout, render — is in Rust. The DSL lowers `native fn`, `draw`, `signal` constructs into typed Rust calls; JS holds the orchestration. So the question isn't "which engine runs JS fastest in the abstract," it's "which engine pays back its cost given how little JS we actually run per frame."

rQuickJS is a register-based interpreter with reference-counted GC and NaN-boxed values. No JIT means no W^X-violating writable-executable pages, no Spectre-via-emitted-code surface, no warmup latency. The cost is steady-state speed (~10× slower than V8 on micro-benchmarks). That cost only shows up when JS is on the hot path; in Carbon it isn't.

V8 and JSC are designed for browser workloads where the engine *is* the application. Their startup costs (initialising tiers, warming inline caches, loading snapshot blobs) make sense for a 30-minute browsing session and not for a 16 ms frame budget. The binary-size cost (10–25 MB) directly contradicts Carbon's positioning.

Hermes is the interesting middle. Built for React Native, it ships precompiled bytecode that runs ~2–4× faster than QuickJS, with no JIT. Cold start is ~15 ms. The attack surface is small. If a future Carbon profile shows JS hot paths consuming > 20% of the frame budget, Hermes is the swap; until then rQuickJS wins on every dimension that matters.

Boa is pure-Rust which is appealing for vendoring discipline, but its perf is below rQuickJS and its compatibility with real-world JS is still maturing. SpiderMonkey is best-in-class engineering wasted on an embedding scenario it isn't designed for.

**Verdict.** **rQuickJS as default; Hermes as the opt-in performance escape hatch documented from day one.** Flips on a measured frame-budget loss.

**Confidence.** High. **Rank.** ★★★★★

---

## D-071 — Bytecode strategy

**Decision.** Parse text JS at runtime, AOT-compile to bytecode, or hybrid?

**Options.** Text parse on first import; AOT-compile bundled bytecode; hybrid (bytecode where possible, text fallback for dev).

**Deep dive.**

Parsing JavaScript is expensive. A naive `eval()` of a 200 KB bundle through QuickJS costs 30–80 ms of pure parsing. AOT compilation moves that work to build time: the build emits `.qbc` artefacts, the runtime mmaps them and interprets directly. Cold-start cost drops to a single-digit millisecond.

Carbon already has the pieces: the DSL pass, esbuild for bundling, rQuickJS's compile API. The disciplines are: (1) make every shipped TS file pre-compiled by default; (2) sign the bytecode artefact along with the rest of the app; (3) maintain a text fallback for dev with HMR; (4) version the bytecode format and refuse to load mismatches.

There's an attack surface gain too: if the runtime never parses text JS, then a malicious file dropped into the install dir cannot smuggle code via parser bugs. The bytecode loader is a much smaller target than a JS parser.

**Verdict.** **AOT bytecode mandatory in release; text fallback dev-only behind a flag.**

**Confidence.** High. **Rank.** ★★★★★

---

## D-072 — Realm topology

**Decision.** One realm per app, per window, or per component?

**Options.** Single realm shared by all windows; one realm per window; one realm per component (heavy isolation).

**Deep dive.**

A QuickJS realm is an independent global object, set of primordials, module cache. Realms are mostly cheap (~1 ms creation, a few hundred KB) but cross-realm references require structured-clone semantics or wrapper objects.

Single-realm is simplest and fastest but couples windows: a leak or panic in one window's JS pollutes the others. Per-component is heavyweight and rarely justified outside extreme isolation contexts.

Per-window strikes the practical balance. Windows are user-perceived isolation boundaries (different documents, different live content); a script error in one shouldn't crash another. The shared module cache means realm creation reuses already-compiled bytecode for common modules (like the framework itself), so per-window cost is mostly the realm allocation, not re-parsing.

Plugin code runs in *its own* realm, never the app's — covered in D-018 and D-110.

**Verdict.** **Realm per window; shared bytecode module cache.**

**Confidence.** Medium. **Rank.** ★★★★

---

## D-073 — TypeScript at runtime

**Decision.** Strip TS at build, or run TS at runtime via a transformer?

**Options.** Strip-only at build (esbuild/swc); runtime TS via tsc; runtime TS via Bun's native TS support.

**Deep dive.**

TypeScript at runtime means parsing and type-stripping on every load. esbuild does this in milliseconds, but it still adds a parser and an AST allocator to the runtime, both attack surface and binary size. There is also no useful runtime semantic: TS types are erased, the runtime sees plain JS.

Strip at build is faster, smaller, and safer. Tsc daemon runs in dev for type checking but never emits runtime artefacts; the bytecode is whatever the bundler produced from the TS source.

Bun's "native TS" feature runs TS-as-JS in the runtime; this is fine for scripts but Carbon ships pre-compiled bytecode. The TS→JS hop happens at build time.

**Verdict.** **Strip TS at build only; bytecode is the runtime artefact.**

**Confidence.** High. **Rank.** ★★★

---

## D-074 — Module loader

**Decision.** ESM, CJS, or custom?

**Options.** Standard ESM (`import`); CJS shim (`require`); custom synchronous loader.

**Deep dive.**

ESM is the default of the modern world, but it is asynchronous in spec, which interacts poorly with synchronous engine boot. CJS is synchronous but legacy. The standard pattern in embedded engines is "ESM semantics, custom synchronous resolver" — the bundler outputs a flat sequence of bytecode modules with dependencies resolved offline, the runtime registers them in order, top-level execution is a sequenced traversal.

This is what rQuickJS already supports via its module API, and it's what esbuild's `format=esm` produces in flat-bundle mode. Top-level await is *not* supported in this model: any module needing it gets rewritten to an explicit `init()` function called by the framework after registration.

**Verdict.** **ESM semantics, custom synchronous loader; forbid top-level await.**

**Confidence.** High. **Rank.** ★★★

---

## D-075 — Async glue between JS event loop and host

**Decision.** How do JS Promises interact with the Tokio reactor?

**Options.** JS-only event loop (`Promise.then` queue); host-driven (Tokio drives JS pump); hybrid.

**Deep dive.**

QuickJS has its own job queue (`JS_ExecutePendingJob`). The host needs to pump this queue between frames so `Promise.then` and `queueMicrotask` deliver. Two integration points:

1. JS Promises that resolve from JS code: handled internally by the engine queue.
2. JS Promises that wrap host work (`fetch`, file IO): the host completes a future, posts a job to the engine queue, the next pump delivers it.

The clean design is: Tokio runs host-side futures; on completion, post to a per-realm queue; the UI thread (or a dedicated JS thread) pumps the queue at frame boundaries. Microtasks within a tick run synchronously to completion before the next frame.

**Verdict.** **Engine queue driven by host scheduler; one pump per frame.**

**Confidence.** Medium. **Rank.** ★★★

---

## D-076 — GC tuning

**Decision.** When and how aggressively does QuickJS GC?

**Options.** Default (allocation threshold); off (manual); idle-driven.

**Deep dive.**

QuickJS uses reference counting plus a cycle collector. Refcount drops are free; the cycle collector runs periodically. The cost is a stop-the-world pause that can spike a frame.

Tuning options:
- Set `JS_SetMemoryLimit` to a per-realm cap.
- Run `JS_RunGC` explicitly at idle (between frames, when the scheduler has nothing to do).
- Disable automatic triggering in latency-sensitive realms; rely on idle-driven collection.

The win: GC never runs during frame work. The cost: a memory ceiling that blocks if exceeded mid-frame.

**Verdict.** **Idle-driven GC, with allocation cap and emergency in-frame fallback.**

**Confidence.** Medium. **Rank.** ★★

---

## D-077 — Stack size

**Decision.** What's the JS stack size per realm?

**Options.** 256 KiB (small); 1 MiB (default-ish); 8 MiB (host-default).

**Deep dive.**

Stack size affects how deep recursion can go before stack overflow. JS doesn't typically recurse deeply, but generated code (parser combinators, tree walkers) sometimes does. Too small triggers spurious overflows; too large wastes RSS per realm.

1 MiB is the sweet spot for an app-shell context: deep enough for any reasonable JS program, small enough that 50 realms cost 50 MiB total. Configurable via `JS_SetMaxStackSize`.

For untrusted plugin realms, drop to 256 KiB as a DoS mitigation.

**Verdict.** **1 MiB default; 256 KiB for untrusted realms.**

**Confidence.** High. **Rank.** ★

# Carbon Performance Dossier

A from-the-silicon-up performance research library for the Carbon native app
framework. The aim is two-fold: pick the right knobs for Carbon, and teach
the reader enough about modern hardware and toolchains that they can hold
their own opinion when the next allocator-of-the-week shows up.

The reader is assumed to know systems programming. The text does not assume
familiarity with each specific subsystem — branch predictors, GPU command
queues, Skia internals, QuickJS internals, mold's parallelism model — those
are explained where they enter the argument.

## Files

| File | Subject |
|---|---|
| `00-index.md` | This file. Executive summary. |
| `01-startup-and-binary.md` | Linking, layout, prefaulting, LTO/PGO/BOLT, cold start. |
| `02-memory.md` | Allocators, arenas, cache lines, NUMA, huge pages, atomics. |
| `03-cpu-microarchitecture.md` | Branch prediction, SIMD, caches, lock-free, schedulers. |
| `04-rendering-and-gpu.md` | Skia/Vello/Impeller, command buffers, glyph cache, vsync. |
| `05-js-engine-and-bytecode.md` | QuickJS internals, bytecode AOT, alternatives, bridge cost. |
| `06-ipc-and-plugin-boundary.md` | Shared memory, ringbuffers, serialization, ABI cost. |
| `07-reactivity-and-scheduling.md` | Solid signals, frame batching, lanes, Char scheduler. |
| `08-layout.md` | Yoga vs Taffy vs custom, caching, dependency tracking. |
| `09-storage-and-io.md` | SQLite tuning, mmap, async IO, asset bundles, compression. |
| `10-networking.md` | TCP vs QUIC, TLS, DNS, sockets, app protocols. |
| `11-build-toolchain-and-dev-loop.md` | Linkers, sccache, Cranelift, HMR, plugin reload. |
| `12-stack-changes-considered.md` | Verdicts: STAY/SWAP/HYBRID for every component. |
| `99-micro-list.md` | 200+ small, concrete wins. Scannable. |

## Performance philosophy (executive summary)

Carbon's edge over Electron, Tauri, React Native and Flutter is that it has
**no DOM, no webview, no virtual machine running the UI**. Every cycle the
app spends is a cycle Carbon chose to spend. That is also the trap: with
nothing pulling for you, every ounce of "fast by default" must be earned
explicitly. The dossier organizes that work into seven principles, ranked
by leverage:

1. **Move work to build time.** The DSL has a Babel pass; the engine has
   a Rust compiler; the JS has a bytecode pre-compiler. Every signal read
   that can be resolved statically, every allocation that can become a
   `const`, every Skia op list that can be recorded once, every layout
   that can be precomputed — do it once, ship the result. Static
   subtree pre-flattening (roadmap 2.E) is the single highest-leverage
   item not yet specified concretely.
2. **Treat the boundary crossings as the budget.** JS↔Rust, UI thread↔
   engine thread, process↔process, host↔plugin, CPU↔GPU. Each crossing
   costs nanoseconds to microseconds. Most app frames touch one of each.
   The fastest framework is the one that crosses fewest boundaries
   per frame; the second-fastest is the one whose crossings are
   batched.
3. **Lay out memory for the cache.** A modern desktop CPU runs at
   3–5GHz, hits L1 in ~4 cycles, hits L2 in ~12, hits L3 in ~40, and hits
   DRAM in 200–300. Sixty-Hz means 16.6ms or roughly 50–80 million
   cycles per frame. Whether that frame fits in the budget is decided
   by which memory the CPU touches, not which instructions it issues.
   Hot data must be packed; signals, scene-graph nodes, and reactive
   subscriptions all want slabs.
4. **Steady state matters more than micro-bench.** Cold start is one
   number you ship with; frame time is a number the user lives in. A
   1.5ms scheduler tick that allocates is worse than a 3ms one that
   doesn't, because the first one will stutter on GC.
5. **Don't fear native code; fear copy-paste of native code.** Plugins
   are SO/DLL/dylib loaded into the host. The C ABI is free. The cost is
   in marshalling, threading, and lifetime. Solve those three; everything
   else is a Cargo.toml line.
6. **Profile what you ship.** PGO and BOLT ship 5–15% perf improvements
   for free if there is a representative benchmark and a CI pipeline.
   Without those, your Skia/glyph/layout code is laid out in the order
   the linker happened to see it.
7. **Don't optimize what you can delete.** Solid's universal renderer,
   the entire VNode layer, the JSX-to-element string mapping, structured
   clone for every worker call — Carbon already deletes most of these.
   Continue deleting.

The seven highest-leverage actions, in order, are summarized at the bottom
of `12-stack-changes-considered.md`. Read 01, 04, 05 and 12 first; the
rest fill in the physics.

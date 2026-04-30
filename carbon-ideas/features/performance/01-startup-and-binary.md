# 01 — Startup and Binary

## What "cold start" actually is

When the user double-clicks a Carbon app, a sequence of events runs that
the user perceives as a single moment. Mechanically:

1. **Kernel `execve`** (Linux), `posix_spawn`+`exec` (macOS), or
   `CreateProcessW` (Windows). The kernel parses the executable header
   (ELF / Mach-O / PE), maps the loader (`ld-linux.so` / `dyld` /
   `ntdll.dll`), and jumps to its entry.
2. **Dynamic loader.** Resolves dependent shared libraries, runs their
   relocations, runs `__attribute__((constructor))` / `+load` /
   `DllMain`, and finally jumps to `_start` → `main`.
3. **Process self-init.** The Rust runtime initializes thread-locals,
   the global allocator, panic hooks. Carbon-specific: spin up Tokio,
   open the renderer, load the JS engine, initialize Skia's GPU
   backend (this allocates the GL/Metal/Vulkan context and compiles
   default shaders), open the JS bytecode, evaluate it.
4. **First frame.** Layout, scene-graph build, command buffer record,
   GPU submit, swap-chain present.

A user perceives "fast" at <100ms, "instant" at <50ms, and "snappy"
through the first frame at <250ms. Cold-start budget for Carbon should
be **under 150ms to first pixel** on a 2020-era laptop, and under 60ms
on M-series Macs and recent AMD desktops. Electron typically takes
800–2000ms; Flutter desktop 200–500ms; Tauri 100–300ms. There is
headroom to be the fastest in the category.

## The physics: demand paging and what mmap really does

When the kernel "loads" a binary it does not read it from disk. It
creates page table entries pointing at the file, marked not-present.
The first time the CPU touches a page, the MMU raises a page fault,
the kernel reads the page (4KB on x86-64, 16KB on Apple Silicon, both
arches support 2MB and 1GB huge pages) from disk via the block layer,
fills the page, and resumes. This is **demand paging**. It is how a
1GB binary can "load" in a millisecond.

The price is that every cold page incurs a page fault later, when the
CPU tries to execute it. A page fault is ~5–10µs on warm SSDs, more on
HDDs, and on NVMe with the page cache populated it is closer to 1–3µs
because no IO actually happens — just the soft-fault cost of the
trap+TLB-update+resume.

Implication: **the order of code in the binary determines startup
cost.** If startup-critical functions are scattered across pages whose
neighbours are never touched, you fault in entire pages just to
execute one function each. If startup-critical functions are colocated,
each fault returns several useful functions worth of code.

This is what BOLT and Propeller solve; see below.

## Static linking vs dynamic linking

| Aspect | Static (musl, no .so) | Dynamic (.so/.dylib/.dll) |
|---|---|---|
| Startup | 0 dyld pass | dyld traversal: ms range |
| Binary size | larger; everything bundled | smaller; deps shared |
| Memory at runtime | one copy in the page cache | shared across processes |
| ASLR / PIE | yes (PIE) | yes |
| Hot reload of plugins | n/a (everything baked) | required path |
| Symbol resolution | done at link | done lazily by dyld |
| Cold start variance | low | high (filesystem state) |

For Carbon the engine itself should be **statically linked except for
plugin dylibs and the platform graphics drivers**. The Rust
runtime, Skia, rQuickJS, Tokio, all dependencies — bake them. Reasons:

- Eliminates `dyld` traversal of ~10 transitive libraries (~5–30ms on
  cold cache).
- Eliminates PLT/GOT indirect-call overhead in the hot path. Calling
  through a PLT stub is a load+branch (~3–5 cycles steady state, but
  every cross-library call goes through it; in QuickJS interpreter
  loops on glibc hosts, that adds up).
- Reduces "DLL hell" / Linux distro fragmentation. The Carbon binary
  works on any glibc ≥ a known floor.

Caveats:

- On macOS you cannot statically link `libSystem`. Don't try; Apple
  forbids it. Mach-O dyld is fast enough.
- On Linux, prefer **musl** for fully static, or use glibc with
  selective static deps (rust default). musl's allocator is poor;
  ship mimalloc / jemalloc explicitly (see `02-memory.md`).
- Plugin dylibs *must* remain dynamic — that's the whole point.

### PIE / PIC tradeoffs

Position Independent Executables (PIE) and Position Independent Code
(PIC) let ASLR randomize load address. Cost: every absolute address in
code becomes a RIP-relative load. On x86-64 this is essentially free
(RIP-relative addressing is a normal mode). On ARM64 it's also free.
On 32-bit x86 it costs a register and a few instructions per access.

Verdict: **enable PIE always.** Defense in depth and the perf cost on
modern arches is unmeasurable.

## Section ordering, cold start, and the BOLT/Propeller win

A compiled binary's `.text` section is laid out in the order the linker
encountered functions, which is roughly source-file order, which is
roughly meaningless. Functions used at startup are scattered;
functions used in the steady-state inner loop are scattered; the icache
and TLB pay for both.

Three tools fix this with profile data:

| Tool | Origin | What it does | Typical gain |
|---|---|---|---|
| **PGO** | LLVM | Profile-guided code gen — branch hints, inlining, register allocation | 5–15% on benchmarks |
| **AutoFDO** | Google | PGO from `perf` samples instead of an instrumented run | 3–10% |
| **BOLT** | Meta | Post-link binary rewriter; reorders functions and basic blocks for icache locality | 5–25%, additive to PGO |
| **Propeller** | Google | Like BOLT but integrated into LLD; fewer build steps | similar to BOLT |

Combined PGO+BOLT on a typical browser engine yields 10–20% steady-state
and similar startup wins.

For Carbon:

- **Phase 1 (now):** ship with `-C lto=thin`, `-C codegen-units=1` for
  release, and `-C panic=abort` to enable cross-function inlining and
  drop unwind tables (~5% binary size). This is free.
- **Phase 2 (after a release benchmark exists):** wire PGO into CI.
  `cargo pgo` exists. Generate profile against a recorded scenario
  (cold start + a 30s scrolling+input session). Re-build with
  `-C profile-use`. ~10% across the board.
- **Phase 3 (steady state):** add BOLT for the engine binary. The setup
  is one extra step (`llvm-bolt engine -o engine.bolt -data=perf.fdata`).
  Yields another 5–10% on top of PGO.

LTO modes:

- **No LTO:** default; each crate compiles independently.
- **ThinLTO:** parallelizable LTO; enables cross-crate inlining without
  serializing the whole link. Recommended for dev-release builds.
- **Fat LTO** (`lto = "fat"`): single-threaded final link of the whole
  program. Slower to build (5–15min for an engine of Carbon's size),
  best codegen. Use for shipping builds.

`-C codegen-units=1` matters even with LTO: it tells rustc not to split
each crate into N parallel codegen pieces, which preserves more
inlining opportunities in front of LTO.

## --gc-sections, --icf=safe, strip

Three linker flags to always set on release builds:

- `--gc-sections` (LLD/mold/gold default-on; need `-ffunction-sections
  -fdata-sections` upstream): drops sections never referenced from
  roots. Rust does this by default. Save 5–20% binary size.
- `--icf=safe` (LLD/mold): identical-code folding. Two functions with
  the same machine code share a single copy. Saves 1–8% on Rust
  binaries because monomorphization produces near-identical
  generic instantiations. `--icf=all` is more aggressive but breaks
  function-pointer-equality. **Use `safe`.**
- `strip --strip-debug` and `objcopy --only-keep-debug` for separated
  debug info. Ship a stripped binary; archive the debug file for crash
  symbolication.

## The UPX trap

Tempting: compress the binary, decompress at startup, smaller download.
Why it's almost always wrong for an interactive app:

1. UPX (and similar) defeat **demand paging**. The whole binary must be
   decompressed into anonymous memory before `main` runs. A 50MB
   binary that would have demand-paged 5MB worth of pages now eagerly
   loads 50MB.
2. The decompressed pages are anonymous, not file-backed. They count
   against RSS forever and can be paged to swap. File-backed pages
   are reclaimed cheaply.
3. Antivirus heuristics flag UPX. Real cost on Windows.

When binary size is an actual constraint (mobile, WASM): use the
toolchain's own size-oriented options instead — `-C opt-level=z`,
strip, ICF, `--gc-sections`, removing `panic_unwind`. UPX is for
demoscene intros.

## MADV_POPULATE_READ, prefaulting, and warmup

`mmap` returns instantly with zero pages resident. The first read or
write to each page faults. For a binary, that's pay-as-you-go, which is
desirable for cold start. For data files (asset bundles, JS bytecode,
glyph caches) it can be:

- `MADV_RANDOM`: tells the kernel "I'll touch this in random order, do
  not readahead beyond the page I touched." Good for sparse access in
  large files. Reduces wasted IO.
- `MADV_SEQUENTIAL`: "I'll read this front-to-back, prefetch
  aggressively, and you can drop the leading pages once I'm past them."
- `MADV_WILLNEED`: "soon I'll touch these pages, please prefetch."
  Async on Linux.
- `MADV_POPULATE_READ` (Linux 5.14+): "fault in these pages now,
  synchronously, without writing them." This is the prefaulting
  primitive. Handy at the end of init: `madvise(bytecode, len,
  MADV_POPULATE_READ)` on a worker thread while the UI thread continues,
  so the first frame's bytecode access doesn't fault.
- `MADV_POPULATE_WRITE`: same but anonymous heap. Useful for
  pre-touching the heap (see `02-memory.md`).
- Windows equivalent: `PrefetchVirtualMemory`.
- macOS: no direct equivalent; touching the pages from a worker thread
  is the workaround.

For Carbon: at the end of `init()`, fire off a worker thread that
prefaults the JS bytecode region, the Skia shader cache region, and the
asset bundle's index. The cost is a few ms of disk IO that was
going to happen anyway, moved off the first-frame path.

## Cold start budget — first frame to pixel

A target budget for Carbon on a 2022 mid-range laptop, NVMe SSD, warm OS
page cache (typical second launch):

| Phase | Budget (ms) | Notes |
|---|---|---|
| Kernel exec + dyld | 5 | static-linked engine, plugins are dlopened later |
| Rust runtime init | 2 | preallocate Tokio runtime |
| Allocator init | <1 | mimalloc statically linked |
| Skia / GPU context | 25 | dominant; pipeline state cache helps |
| JS engine + bytecode load | 10 | mmap + parse-already-bytecode |
| Plugin dlopen (per plugin) | 3 | parallelize with Skia init |
| App entry eval | 5 | bytecode |
| First scheduler tick | 2 | scheduler init + initial signal evaluation |
| Layout (initial) | 5 | Taffy on N nodes; cache results |
| First scene-graph commit | 5 | record initial picture |
| First GPU submit + present | 15 | swap chain dependency |
| **Total** | ~75ms | first pixel |

Cold cache (first ever launch) doubles to triples this. The dominant
variability is Skia's GPU context creation; on Windows D3D12 can be
20–80ms because of driver shader compilation. **Pipeline-state caching
(see `04-rendering-and-gpu.md`)** is what flattens that variance.

## Carbon-specific bottlenecks at startup

These are the points where Carbon's current spec leaves money on the
table.

1. **rQuickJS context creation.** QuickJS spins a global object,
   registers built-ins, and walks intrinsic constructors. ~3–8ms.
   `rQuickJS` adds Rust glue per context. Recommendation: create one
   context, reuse across the app's lifetime; avoid per-window
   contexts unless windows must be isolated. See `05-js-engine-and-bytecode.md`.
2. **Bytecode parse vs source parse.** `qjsc -c` produces a binary
   bytecode blob; loading is ~10–50× faster than parsing source. The
   DSL pipeline already produces a bundle; the bundle should be
   compiled to bytecode at build time, not at run time. **This is one
   of the seven highest-leverage actions**.
3. **Plugin discovery.** Walking a `plugins/` directory and reading
   manifests at startup is dozens of stat calls. Bake the plugin list
   into the binary at build time (it's known); resolve the dylib paths
   to absolute at install. Lazy-`dlopen` plugins on first use, not at
   startup.
4. **Skia backend selection.** Detecting whether to use Vulkan / Metal
   / D3D12 / GL takes a roundtrip with the driver. Cache the choice
   in `~/.config/carbon/gpu.json` keyed by GPU PCI ID; skip detection
   on subsequent runs.
5. **Layout on first frame.** If the initial tree has thousands of
   nodes (a settings page, a chart), Taffy chews CPU on a thread that
   should be presenting. Pre-compute the initial tree's layout at
   build time when the tree is statically known (roadmap 2.E option 3).
6. **Connect-back to dev tools / telemetry.** Synchronous calls home
   are forbidden in startup. Defer to after first frame. Sounds
   obvious; gets violated under deadline.

## Tools to use

Linux:

- `perf record -e cycles -p <pid>` then `perf report` for sampling
  profiling.
- `perf stat -d` for cache/branch counters.
- `strace -c -tt -T ./engine` to see syscall histograms; cold-start
  often has surprise `openat` storms.
- `eu-readelf -a` and `bloaty` for binary anatomy.
- `LD_DEBUG=symbols ./engine` to dump dyld activity.

macOS:

- Instruments → Time Profiler. App Launch template.
- `dyld_usage` (deprecated but useful).
- `DYLD_PRINT_STATISTICS=1 ./engine` prints dyld phase timings.

Windows:

- ETW via Windows Performance Recorder + WPA. The "First Level Triage"
  template covers cold start.
- `xperf` for tracing if you want CLI.
- `.NET` is not in the loop; ignore CLR-specific tooling.

Cross-platform:

- `tracy` profiler, instrumented zones at every cold-start phase.
  Runs in-process, ~30ns per zone, frame-aligned. Worth wiring in once.

## Recommendations, ranked

1. **Compile JS to QuickJS bytecode at build time and mmap it at
   start.** Largest single startup win after the trivial linker flags.
   Effort: S.
2. **Cache the GPU backend selection and pipeline state objects.**
   Eliminates the worst-case 60ms Windows shader compile spike on
   second launch. Effort: M.
3. **Static-link the engine; ship plugins as dynamic.** Eliminates
   ~10–30ms of dyld; gives one binary to ship. Effort: S.
4. **Adopt mold (Linux), default LLD (macOS/Windows), and
   `--icf=safe`.** Build speed and binary size win. Effort: S.
5. **Wire PGO into release builds once a benchmark scenario exists.**
   ~10% steady-state win. Effort: M, after scenario exists.
6. **Add BOLT post-link step.** Another 5–10%. Effort: S after PGO.
7. **`MADV_POPULATE_READ` the JS bytecode + shader cache from a
   worker thread post-init.** Removes the first-frame fault stall.
   Effort: S.

What to defer:

- AutoFDO (use PGO first; AutoFDO is for when you cannot run an
  instrumented binary).
- Custom section ordering by hand. BOLT does this; don't pre-empt it.
- `-Oz`. Use `-O3` with LTO+ICF; size will be fine and perf is better.

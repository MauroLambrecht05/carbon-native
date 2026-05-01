# Performance-Focused Languages and DSLs — Research Dump

A curated catalog for a Tauri-like (Rust + webview) desktop framework. Each entry: strength, concrete perf superpower, fit note, maturity, home.

---

## Systems Languages

### 1. Zig
- **Strong at:** Explicit, low-overhead systems programming with `comptime`.
- **Perf superpower:** `comptime` performs full Turing-complete compile-time evaluation, generic specialization without monomorphization bloat; produces tiny statically-linked binaries (Hello World ~7 KB stripped). Cross-compiles trivially with bundled libcs.
- **Fit:** Excellent for native modules, plugin loaders, IPC channel code, or replacing C/C++ build dependencies (Zig as a C/C++ compiler driver). Could host the host-side webview shim with smaller footprint than Rust.
- **Maturity:** Pre-1.0 (0.13 era), ABI churn between releases; production users include Bun, TigerBeetle.
- **Home:** https://ziglang.org

### 2. Odin
- **Strong at:** Data-oriented design, game/graphics-friendly systems language.
- **Perf superpower:** First-class SOA arrays (`#soa`), implicit context system, predictable codegen via LLVM; no hidden allocations. Used in EmberGen (real-time fluid sim) shipping commercially.
- **Fit:** Great for renderer-side work or layout engines where struct-of-arrays cache layout dominates throughput.
- **Maturity:** Stable enough for commercial graphics tools; smaller ecosystem than Zig.
- **Home:** https://odin-lang.org

### 3. Jai (Jonathan Blow)
- **Strong at:** Game-dev oriented systems language with arbitrary compile-time execution.
- **Perf superpower:** Full program execution at compile time (bake assets, codegen tables). Reportedly compiles Sokoban-class games in <1s clean build.
- **Fit:** Interesting but closed beta; not recommendable as a dependency. Idea-mining only.
- **Maturity:** Closed beta, no public release.
- **Home:** https://jai.community/ (community)

### 4. C3
- **Strong at:** "Better C" — modern syntax, compatible with C ABI.
- **Perf superpower:** LLVM backend, contracts/macros without runtime cost, slices and SIMD vector types built in.
- **Fit:** Niche; C interop layer or scripting embedded engine. Less ergonomic than Zig for the same role.
- **Maturity:** 0.6.x; small community.
- **Home:** https://c3-lang.org

### 5. Hare
- **Strong at:** Minimal, no-LLVM systems language (qbe backend).
- **Perf superpower:** Extremely fast compile times due to qbe (often <100ms for small programs); tiny static binaries; no dependencies on LLVM.
- **Fit:** Build-time tooling or microservice sidecars. Limited platform support (no Windows officially) hurts desktop fit.
- **Maturity:** Alpha; Linux/BSD focused.
- **Home:** https://harelang.org

### 6. Nim
- **Strong at:** Python-like syntax compiling to C/C++/JS with macros.
- **Perf superpower:** ARC/ORC memory model (deterministic, no GC pause); compile-time term-rewriting macros yield C-equivalent speed (within 1-5% of C on shootout).
- **Fit:** Could write the CLI/build tool, or even cross-compile UI logic to JS for the webview layer. Status' nimbus Eth2 client proves production scale.
- **Maturity:** 2.x stable; ecosystem moderate.
- **Home:** https://nim-lang.org

### 7. D
- **Strong at:** C++ alternative with GC + `@nogc` + betterC modes.
- **Perf superpower:** CTFE (compile-time function evaluation), three backends (DMD/LDC/GDC); `betterC` strips runtime for embedded use. Weka.io storage stack written in D, shipping at >1M IOPS.
- **Fit:** Reasonable host language; heavy GC by default makes Rust-equivalence harder.
- **Maturity:** Production-stable, niche.
- **Home:** https://dlang.org

### 8. Vale
- **Strong at:** Memory safety without GC or borrow checker (generational references).
- **Perf superpower:** Generational references + region borrowing aim for Rust-class perf with C#-class ergonomics; HGM (hybrid-generational memory) is research-novel.
- **Fit:** Watch only; not production-ready but the region model is interesting for plugin sandboxing.
- **Maturity:** Research/preview.
- **Home:** https://vale.dev

### 9. Mojo
- **Strong at:** Python-superset language built on MLIR for ML/numerical perf.
- **Perf superpower:** Reported 35,000x speedup over CPython on Mandelbrot (Modular's blog); native MLIR dialects mean single source CPU+GPU. AOT-compiled with deterministic ownership (`var`/`let`).
- **Fit:** Overkill for desktop UI, but extremely interesting if your framework exposes ML inference (image processing, on-device AI features) — single language for hot path + glue.
- **Maturity:** v25.x, still partly proprietary stdlib; rapidly maturing.
- **Home:** https://www.modular.com/mojo

---

## Functional / Managed with Serious Perf

### 10. OCaml
- **Strong at:** ML-family, native-code compiler with very fast startup.
- **Perf superpower:** Compiles to native code in seconds; predictable minor-GC (sub-ms pauses); OCaml 5 added multicore + effects. Used by Jane Street trading systems and the Rust compiler itself (via Coq/F* indirectly), Flow, Hack.
- **Fit:** Strong candidate for the build tool / type checker / DSL host of your framework (cf. Reason/Melange compiling to JS for UI).
- **Maturity:** Industrial-strength.
- **Home:** https://ocaml.org

### 11. Roc
- **Strong at:** Pure functional with no GC pauses (reference-counted, in-place mutation).
- **Perf superpower:** Opportunistic in-place mutation when refcount=1 — pure code with mutation-class throughput; LLVM backend; "platforms" architecture lets Roc be embedded into a host (Rust!).
- **Fit:** Excellent — Roc is *literally* designed to be embedded into a Rust host. Could be the user-facing scripting/extension language for your framework.
- **Maturity:** 0.0.x preview; design stable, polish ongoing.
- **Home:** https://www.roc-lang.org

### 12. MLton (Standard ML)
- **Strong at:** Whole-program optimizing SML compiler.
- **Perf superpower:** Whole-program monomorphization + defunctionalization gives C-class numeric performance from a polymorphic functional language; consistently within 2x of C on benchmarks game.
- **Fit:** Compile times are slow (whole-program), unsuitable for iterative dev, but a model for build-time codegen.
- **Maturity:** Mature, niche.
- **Home:** http://mlton.org

### 13. Haskell (GHC)
- **Strong at:** Lazy pure functional with aggressive optimization passes.
- **Perf superpower:** Stream fusion, RULES rewrites, SpecConstr, Strict pragmas; GHC 9.x linear types; `INLINE` + rewrite rules can produce loops competitive with C. Facebook Sigma anti-abuse runs Haskell at trillion req/day.
- **Fit:** Unlikely host language, but the "rewrite rules" technique is something to steal for your own DSL.
- **Maturity:** Mature; GC pauses still a concern.
- **Home:** https://www.haskell.org

---

## BEAM Family (Honest Tradeoffs)

### 14. Erlang / Elixir / Gleam
- **Strong at:** Soft real-time, massive concurrency, fault tolerance.
- **Perf superpower:** Preemptive per-process scheduler with reductions counter — no single process can starve others; sub-millisecond GC because each lightweight process has its own heap. WhatsApp scaled to 2M connections per box.
- **Honest tradeoffs:** Single-threaded *numeric* throughput is mediocre (10-100x slower than C on tight loops); not suited for hot codepaths like rendering, parsing, or compression. NIFs (Rust via Rustler) are how you escape.
- **Fit:** Wrong tool for a Tauri-like *frontend* runtime; right tool if your framework includes a backend/service tier with many websocket clients.
- **Maturity:** Production-grade (Erlang) / mainstream (Elixir) / 1.0 stable (Gleam, typed).
- **Home:** https://www.erlang.org / https://elixir-lang.org / https://gleam.run

---

## GPU / Parallel DSLs

### 15. CUDA
- **Strong at:** NVIDIA GPU compute, unmatched ecosystem.
- **Perf superpower:** Direct access to tensor cores, warp-level primitives, async copy; cuBLAS/cuDNN are the perf ceiling for matmul/conv.
- **Fit:** Optional backend if framework offers GPU-accelerated effects (blur, video filters).
- **Maturity:** Industry standard, NVIDIA-only.
- **Home:** https://developer.nvidia.com/cuda-toolkit

### 16. OpenCL C / SYCL
- **Strong at:** Cross-vendor GPU/CPU/FPGA compute.
- **Perf superpower:** SYCL (single-source C++) gives near-CUDA perf via Intel oneAPI / AdaptiveCpp; runs on NVIDIA, AMD, Intel.
- **Fit:** Cross-platform GPU compute without locking to NVIDIA — relevant for desktop framework targeting all 3 vendors.
- **Maturity:** Mature; OpenCL declining, SYCL ascending.
- **Home:** https://www.khronos.org/sycl/

### 17. Halide
- **Strong at:** Image/array pipeline DSL with separated algorithm + schedule.
- **Perf superpower:** Same algorithm, swap schedules to retarget CPU SIMD/GPU/Hexagon DSP; Adobe Photoshop and Google Pixel cameras use it. Often 2-10x over hand-tuned C for stencil pipelines.
- **Fit:** Perfect if framework exposes image filters / SVG rasterization / blur effects.
- **Maturity:** Production (Google, Adobe).
- **Home:** https://halide-lang.org

### 18. Futhark
- **Strong at:** Functional data-parallel language compiling to GPU.
- **Perf superpower:** Whole-program fusion + flattening of nested parallelism; benchmarks match hand-written CUDA on many parallel problems while being purely functional.
- **Fit:** Good for batch image/data processing modules.
- **Maturity:** Stable, academic-led but production users exist.
- **Home:** https://futhark-lang.org

### 19. Triton (OpenAI)
- **Strong at:** Python DSL for GPU kernels, block-level abstraction.
- **Perf superpower:** FlashAttention written in Triton matches hand-tuned CUDA; auto-handles shared memory tiling/coalescing.
- **Fit:** Niche unless you ship ML; great escape hatch for custom kernels.
- **Maturity:** Production at OpenAI/Meta.
- **Home:** https://triton-lang.org

### 20. TVM / Apache TVM
- **Strong at:** ML compiler with auto-tuning across hardware.
- **Perf superpower:** AutoTVM/Ansor search schedule space; outperforms vendor libs on niche shapes; deploys to WebGPU, Vulkan, Metal, CUDA.
- **Fit:** Relevant if shipping on-device ML; WebGPU backend aligns with webview.
- **Maturity:** Apache top-level project.
- **Home:** https://tvm.apache.org

### 21. MLIR
- **Strong at:** Multi-level IR framework for building compilers/DSLs.
- **Perf superpower:** Reusable dialects (Linalg, Affine, GPU, SPIRV); used by Mojo, Triton, IREE, TensorFlow.
- **Fit:** If your framework defines its own DSL (e.g. for layout or animation), MLIR is the modern toolkit.
- **Maturity:** LLVM project, production.
- **Home:** https://mlir.llvm.org

### 22. ISPC (Intel SPMD Program Compiler)
- **Strong at:** SPMD-on-SIMD — write scalar-looking code, compile to AVX-512.
- **Perf superpower:** 4-8x over auto-vectorized C on real workloads; powers Embree (Intel ray tracer), UE5 Nanite culling.
- **Fit:** Excellent for any CPU-side hot path — image compositing, layout, hit-testing — that benefits from SIMD without writing intrinsics.
- **Maturity:** Production, Intel-supported.
- **Home:** https://ispc.github.io

---

## Shader DSLs

### 23. WGSL
- **Strong at:** WebGPU's shader language; secure-by-design.
- **Perf superpower:** Designed for cross-vendor portability; naga toolchain compiles to SPIR-V/MSL/HLSL/GLSL.
- **Fit:** **Strongly fits** a webview-based framework — WebGPU is the future GPU API in browsers and via wgpu in native Rust. Already aligns with Tauri's natural GPU story.
- **Maturity:** Stable spec; broad browser support 2024-2025.
- **Home:** https://www.w3.org/TR/WGSL/

### 24. GLSL / HLSL
- **Strong at:** Established shader languages (Vulkan/OpenGL / DirectX).
- **Perf superpower:** Battle-tested compilers (DXC, glslang); HLSL SM 6.6+ supports wave intrinsics, mesh shaders.
- **Fit:** Use via cross-compilation if you target older platforms.
- **Maturity:** Industrial.
- **Home:** https://www.khronos.org/opengl/wiki/OpenGL_Shading_Language / https://learn.microsoft.com/windows/win32/direct3dhlsl/

### 25. Slang
- **Strong at:** Modern shader language with generics, modules, autodiff.
- **Perf superpower:** Generics without specialization explosion; differentiable shaders for neural graphics; compiles to SPIR-V/DXIL/Metal/CUDA/CPU.
- **Fit:** Best-in-class shader DSL if framework offers advanced rendering.
- **Maturity:** Khronos-adopted (2024); production at NVIDIA.
- **Home:** https://shader-slang.com

### 26. Rust-GPU
- **Strong at:** Write GPU shaders in Rust, compile to SPIR-V.
- **Perf superpower:** Share types/code between CPU and GPU; Embark Studios uses it.
- **Fit:** Natural if framework is Rust-based; reduces context-switch cost for devs.
- **Maturity:** 0.x; usable but rough.
- **Home:** https://github.com/Rust-GPU/rust-gpu

---

## Numerical / Array DSLs

### 27. APL family — BQN, K, q/kdb+
- **Strong at:** Array-oriented programming with tacit notation.
- **Perf superpower:** kdb+ benchmarks at billions of records/sec on financial time series; CBQN interpreter beats many JIT'd languages on whole-array ops; primitives are SIMD-vectorized in C.
- **Fit:** Niche; could be embedded for a "data view" component or analytics widget. Very compact codebases.
- **Maturity:** kdb+ is industrial (finance); BQN/K are smaller communities.
- **Home:** https://mlochbaum.github.io/BQN/ / https://kx.com

### 28. Julia
- **Strong at:** Scientific computing, multiple dispatch + LLVM JIT.
- **Perf superpower:** Type-specialized native code on first call; reaches Fortran-class performance on numeric kernels; PackageCompiler.jl now allows AOT for startup-sensitive use.
- **Fit:** Heavy runtime (~150MB) makes it poor for embedded UI; relevant for a "data science extension" companion process.
- **Maturity:** 1.x stable.
- **Home:** https://julialang.org

### 29. Fortran (modern: 2018/2023)
- **Strong at:** Dense numerical computing, HPC.
- **Perf superpower:** Aliasing-free arrays (no `restrict` needed) → compilers vectorize aggressively; still leads many Top500 codes; Coarray Fortran for distributed memory.
- **Fit:** Not a UI language, but if your framework computes anything numerical (charts, simulations), wrapping a Fortran lib via FFI is a perf win.
- **Maturity:** Industrial; LFortran/flang modernizing.
- **Home:** https://fortran-lang.org

### 30. Chapel
- **Strong at:** Productive parallel programming (PGAS).
- **Perf superpower:** Single-source for laptop-to-supercomputer; outperforms MPI+OpenMP in productivity-perf studies.
- **Fit:** Overkill for desktop framework.
- **Maturity:** 2.x, HPE-backed.
- **Home:** https://chapel-lang.org

### 31. X10 / Habanero (legacy)
- **Strong at:** Async + places concurrency model (PGAS).
- **Perf superpower:** Influenced async/await; now mostly historical (basis for many newer models).
- **Fit:** Historical; ideas survive in Chapel/Rust async.
- **Maturity:** Inactive.
- **Home:** http://x10-lang.org

---

## Stream / Dataflow / Synchronous

### 32. StreamIt / Lucid / Esterel
- **Strong at:** Synchronous dataflow / reactive systems.
- **Perf superpower:** Esterel guarantees deterministic reactions in bounded time — used in Airbus avionics; StreamIt compiler does whole-graph fusion and pipeline parallelization.
- **Fit:** The synchronous-language paradigm maps interestingly to UI reactivity (cf. SolidJS signals); could inspire your framework's reactive core. Production use rare outside aerospace.
- **Maturity:** Esterel: industrial niche; StreamIt/Lucid: research.
- **Home:** https://www.college-de-france.fr/site/gerard-berry/Esterel.htm

---

## Build / Codegen DSLs

### 33. Bazel / Starlark
- **Strong at:** Hermetic, cacheable builds at scale.
- **Perf superpower:** Remote caching + remote execution; sub-second incremental rebuilds on huge codebases.
- **Fit:** If framework targets large monorepos / corporate users; Tauri itself is cargo-based, but Bazel rules for Rust+JS exist.
- **Maturity:** Production (Google, many).
- **Home:** https://bazel.build

### 34. Nix
- **Strong at:** Reproducible builds and environments.
- **Perf superpower:** Content-addressed store; binary caches; no rebuild if inputs identical.
- **Fit:** Excellent dev-env story for contributors to your framework; release reproducibility.
- **Maturity:** Production; learning curve real.
- **Home:** https://nixos.org

### 35. Buck2
- **Strong at:** Meta's rewrite of Buck in Rust; remote-execution-first.
- **Perf superpower:** Starlark-driven, fully parallel, action-graph-aware; ~2x Bazel on Meta's internal benchmarks.
- **Fit:** Same niche as Bazel, more modern.
- **Maturity:** Open-sourced 2023, production at Meta.
- **Home:** https://buck2.build

---

## Regex / Parser Perf

### 36. Hyperscan
- **Strong at:** High-throughput multi-pattern regex (Intel).
- **Perf superpower:** Matches thousands of regexes simultaneously at 10+ Gbps via SIMD NFA; powers Suricata IDS.
- **Fit:** Overkill for UI but invaluable if framework includes log/text scanning features.
- **Maturity:** Production.
- **Home:** https://www.hyperscan.io

### 37. RE2
- **Strong at:** Linear-time regex (no catastrophic backtracking).
- **Perf superpower:** Guaranteed O(n) matching; safe for untrusted patterns.
- **Fit:** Safer regex engine for any user-provided patterns in your framework.
- **Maturity:** Google production.
- **Home:** https://github.com/google/re2

### 38. Ragel
- **Strong at:** State-machine compiler for protocol parsing.
- **Perf superpower:** Generates branch-table state machines competitive with hand-written C; Mongrel HTTP parser used it.
- **Fit:** Could power IPC framing or URL/path parsing in your framework.
- **Maturity:** Mature, low activity.
- **Home:** https://www.colm.net/open-source/ragel/

### 39. Pest / ANTLR / Lex-Flex
- **Strong at:** Parser generators (PEG / LL(*) / lexer).
- **Perf superpower:** Pest (Rust) PEG with ergonomic grammar; ANTLR4 has adaptive LL(*); Flex lexers approach hand-written speed.
- **Fit:** Pest fits naturally if framework has Rust core and needs config/template parsing.
- **Maturity:** All production.
- **Home:** https://pest.rs / https://www.antlr.org

---

## Query Engines on Hot Paths

### 40. DuckDB
- **Strong at:** In-process analytical SQL.
- **Perf superpower:** Vectorized execution + Hyper-Pipeline; outperforms Pandas/Polars on many TPC-H queries while embedded in your process.
- **Fit:** Excellent if framework offers data-grid components — embed DuckDB instead of writing aggregation code.
- **Maturity:** 1.x stable, exploding adoption.
- **Home:** https://duckdb.org

### 41. ClickHouse SQL
- **Strong at:** Columnar OLAP at massive scale.
- **Perf superpower:** SIMD-vectorized operators; query response in tens of ms over billions of rows.
- **Fit:** Server-side companion only.
- **Maturity:** Production.
- **Home:** https://clickhouse.com

### 42. Datalog (Soufflé, Datafrog, Differential Dataflow)
- **Strong at:** Recursive queries with polynomial-time guarantees.
- **Perf superpower:** Soufflé compiles Datalog to parallel C++; used by Doop static analyzer. Differential Dataflow gives incremental updates over changing inputs.
- **Fit:** Interesting for reactive UI: differential dataflow is essentially "reactive on steroids" and could power state propagation in a framework.
- **Maturity:** Research-to-production.
- **Home:** https://souffle-lang.github.io / https://github.com/TimelyDataflow/differential-dataflow

---

## WebAssembly as a Perf Target

### 43. Wasm + WIT + Component Model
- **Strong at:** Sandboxed, portable, fast-startup compute.
- **Perf superpower:** Wasmtime+Cranelift cold start in <1ms; AOT-compiled Wasm typically 1.5-2x slower than native (often less); WIT (Wasm Interface Types) gives strongly-typed cross-language interop.
- **Fit:** **Excellent for plugin systems** — let users ship plugins in any language compiled to Wasm, sandboxed, fast cold start. Tauri 2.x already eyes this.
- **Maturity:** Wasmtime production (Fastly, Shopify, Microsoft); Component Model stabilizing.
- **Home:** https://wasmtime.dev / https://component-model.bytecodealliance.org

---

## Exotic / Research

### 44. Terra
- **Strong at:** Low-level language staged from Lua.
- **Perf superpower:** Lua metaprograms generate LLVM IR at runtime → write a JIT in 100 lines; Ebb (physical sim DSL) built on it.
- **Fit:** Idea-level inspiration for a stageable codegen layer.
- **Maturity:** Research, low activity.
- **Home:** https://terralang.org

### 45. Egg / Egglog (equality saturation)
- **Strong at:** Optimization via e-graphs.
- **Perf superpower:** Discovers rewrites that beat hand-tuned heuristics (used in Herbie, Cranelift's egraph mid-end, Dr.LoJekyll). Can replace ad-hoc peephole passes.
- **Fit:** If you build your own DSL/IR, egglog gives you world-class optimization for cheap.
- **Maturity:** Active research, used in Cranelift production.
- **Home:** https://egraphs-good.github.io

---

## Cross-Cutting Takeaways

1. **MLIR is the modern compiler substrate.** Mojo, Triton, IREE, TVM all bet on it. If your framework grows a DSL (layout, animation, reactive), build it on MLIR rather than rolling a tree-walker.
2. **WGSL + WebGPU is the obvious GPU story** for a Tauri-like framework — it aligns with the webview's natural GPU API, runs on wgpu natively, and is portable.
3. **Wasm + Component Model is the obvious plugin story** — sub-ms cold start, sandboxing, polyglot. This is the single most-impactful architectural choice for a modern desktop framework.
4. **Roc is uniquely positioned for embedding** in a Rust host — its "platform" model was designed for this exact case. Offer it as the user-facing scripting layer.
5. **Zig is the obvious "C replacement"** for native shims: tiny binaries, comptime, painless cross-compile. Even using `zig cc` as your C compiler accelerates builds.
6. **Differential Dataflow / Datalog** for reactive state propagation is underappreciated — beats hand-rolled signals once dependency graphs grow.
7. **ISPC + Halide** are the "10x SIMD" escape hatches for image/layout hot paths; both compose with C/Rust ABI.
8. **BEAM is the wrong tool for hot UI paths** — use it only if shipping a server-side companion. Numeric throughput is its weak spot.
9. **Egglog** lets a small team punch above their weight on optimization passes — relevant if you JIT/compile user code.
10. **Build perf matters**: Buck2 / Bazel / Nix scale far past Cargo for monorepo cases your framework users may hit.

---

## Quick Index by Tauri-Concern

| Concern | First-pick languages/DSLs |
|---|---|
| **Smaller native shim than Rust** | Zig, Odin, Nim |
| **Plugin / extension language** | Wasm+WIT, Roc, Mojo, Lua/Terra |
| **GPU shaders** | WGSL (default), Slang (advanced), Rust-GPU |
| **GPU compute (effects)** | WGSL compute, Halide, Triton, SYCL |
| **CPU SIMD hot paths** | ISPC, Halide, Rust `std::simd`, Mojo |
| **Reactive state engine** | Differential Dataflow, Esterel-style synchronous, Datalog |
| **Embedded data/query** | DuckDB, kdb+ (paid), SQLite |
| **Parsing config/templates** | Pest, Ragel, RE2, Hyperscan (multi-regex) |
| **Build system at scale** | Buck2 > Bazel, Nix for envs |
| **Compile-time codegen / DSL host** | MLIR, Egglog, Zig comptime, OCaml ppx |
| **Numerical / charting backend** | Julia, Fortran via FFI, Mojo |
| **Server-side companion (many connections)** | Elixir/Erlang/Gleam |
| **Cold-start sensitive plugin runtime** | Wasmtime+Cranelift, OCaml native, Zig |
| **Whole-program optimization model** | MLton, Futhark, Buck2 link-time tricks |

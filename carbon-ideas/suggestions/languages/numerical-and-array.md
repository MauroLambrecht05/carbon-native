# Numerical and Array Languages — When the Framework Hosts Data-Heavy Surfaces

If your Tauri-like app ships data-grid widgets, charting, scientific simulation, or analytics dashboards, you eventually want code that thinks in arrays — not loops over rows. This file catalogues the realistic numerical languages, plus a few exotic-but-illuminating ones whose ideas are worth stealing even when the language itself doesn't ship.

---

## Julia
**Best for:** Heavy on-device numerical computation called from the Rust core.
**Superpower:** Multiple dispatch + LLVM JIT means type-specialised native code is generated on first call; reaches Fortran-class performance on numeric kernels. PackageCompiler.jl now allows AOT for startup-sensitive use. Rich scientific ecosystem (DifferentialEquations.jl, JuMP, Flux).
**Honest tradeoff:** ~150 MB runtime is heavy for a desktop bundle. JIT warmup ("time to first plot") has been the meme for years; AOT helps but isn't seamless. Threading is much improved but still not the language's strong suit for pinned-realtime work.
**Where it plugs in (Tauri-like context):** A "data science extension" companion process invoked by the Rust core for chart computation, simulation, statistical analysis. Not the desktop process itself.
**Maturity:** Mature (1.x).
**Home:** https://julialang.org

## Fortran (modern: 2018 / 2023)
**Best for:** Linking against industrial numerical kernels you would never rewrite.
**Superpower:** Aliasing-free arrays without `restrict` annotations, so compilers vectorise aggressively; still leads many Top500 codes. LFortran and flang are modernising the toolchain. Coarray Fortran for distributed memory.
**Honest tradeoff:** Not a UI language under any reading. Calling into Fortran libs from Rust requires careful ABI handling. Hiring has been hard for two decades and isn't getting easier.
**Where it plugs in:** FFI against an existing Fortran numerical lib (BLAS/LAPACK, atmospheric models, finite-element solvers) when your app does the kind of computation Fortran has done since 1957.
**Maturity:** Battle-tested.
**Home:** https://fortran-lang.org

## Chapel
**Best for:** Productive parallel programming on a single laptop *or* a supercomputer with the same source.
**Superpower:** PGAS (Partitioned Global Address Space) model lets you write parallel-array code that scales from one core to a cluster without rewriting. Outperforms MPI+OpenMP in productivity-perf studies. HPE-backed.
**Honest tradeoff:** Overkill for desktop. Runtime is heavyweight. Ecosystem is HPC-shaped, not app-shaped. Hiring is hard.
**Where it plugs in:** Almost nothing in a typical Tauri-like framework. If your app's "compute backend" is a real cluster, Chapel is interesting. Otherwise skip.
**Maturity:** Mature in HPC, niche elsewhere.
**Home:** https://chapel-lang.org

## MLton (Standard ML)
**Best for:** Build-time codegen where whole-program optimisation pays off.
**Superpower:** Whole-program monomorphisation + defunctionalisation gives C-class numeric performance from a polymorphic functional language; consistently within 2× of C on shootout benchmarks. The compiler is itself a model for aggressive whole-program FP optimisation.
**Honest tradeoff:** Whole-program compile times are slow — unsuitable for iterative dev. Standard ML is a niche dialect. Ecosystem is academic.
**Where it plugs in:** Build-time tool that does heavy data shuffling once and emits a generated artifact. Not iterative-dev surface area. Mostly an idea reservoir for "what whole-program FP optimisation looks like."
**Maturity:** Mature, niche.
**Home:** http://mlton.org

## APL / BQN / K / q (kdb+)
**Best for:** Embedded data-view widgets, analytics surfaces, or compact in-app query languages.
**Superpower:** Array-oriented programming. kdb+ benchmarks at billions of records/sec on financial time series. CBQN beats many JIT'd languages on whole-array operations. Primitives are SIMD-vectorised in C. Codebases are an order of magnitude smaller than equivalent Python.
**Honest tradeoff:** Glyph-heavy syntax (APL) or terse symbol soup (K/q) makes onboarding a wall — small communities, niche hiring. kdb+ is *commercial* and expensive; BQN/K are smaller communities.
**Where it plugs in:** Embed BQN or K-style interpreter as a power-user query language for a data-grid component. Inspirational for designing your own compact in-app analytics DSL — even if you ship SQL/DuckDB on top, the array-programming primitives are the foundational mental model.
**Maturity:** kdb+ battle-tested in finance; BQN/K emerging / niche.
**Home:** https://mlochbaum.github.io/BQN/  ·  https://kx.com

---

## Recommendation

**Most Tauri-like apps don't need anything on this list.** That is the honest answer. A note-taking app, a code editor, a chat client, a productivity tool — none of these are bottlenecked on array math. Reach for these languages only when your framework genuinely hosts data-heavy surfaces: charting libraries, simulation widgets, on-device analytics, scientific notebooks.

**When you do need it, the realistic pick is Julia in a sidecar process — not embedded.** Julia's runtime is too large to embed in a desktop bundle, but as an out-of-process worker invoked over a JSON or MessagePack channel, it gives you Fortran-class numeric performance with an interactive language for end users to script their own computations. Pair it with Pluto.jl-style notebook UX for the data-science angle. The Rust core never sees the JIT cost.

**Fortran is for FFI, not authorship.** If your app calls BLAS/LAPACK, an atmospheric model, or any of the dozens of industrial numerical libraries that have been Fortran since the 70s, link against them via Rust FFI and call it done. Don't try to write new Fortran in 2026.

**APL/BQN/K is a *design* lesson.** Even if you never embed a real APL interpreter, the array-oriented mental model — apply operations to whole arrays, compose with rank polymorphism, prefer vectorised primitives — produces dramatically smaller codebases for any computation that maps over collections. If you build a custom in-app query DSL for power users, look at K and q before you look at SQL: their primitives are dense, composable, and shockingly easy to optimise. **kdb+ ships at billions of records per second** for a reason that is mostly about the language design, not the runtime.

**Chapel and MLton are watch-list entries.** Chapel matters when your framework grows real cluster compute — uncommon for desktop. MLton is interesting only as a model for "what whole-program FP optimisation can do"; the Rust ecosystem will catch up via Cranelift/egglog before MLton itself becomes a realistic dependency.

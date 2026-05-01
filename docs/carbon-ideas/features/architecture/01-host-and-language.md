# 01 — Host and Language

The host is the long-lived native binary that owns the GPU device, the plugin processes, the JS engine, and every syscall the app makes. Choices here propagate up through every other layer.

---

## D-001 — Host language

**Decision.** What language hosts the engine, owns the scene graph, drives Skia, and embeds the JS runtime?

**Options.**

- **Rust** (current).
- **C++ 20/23** (Skia's native habitat; what Chromium/Flutter use).
- **Zig** (compiler maturing; great C interop; small).
- **Swift** (Apple-first; cross-platform tooling thin on Linux).
- **C# / .NET AOT** (mature GC, but GC).

**Tradeoff matrix.**

| Option | Perf | Memory safety | FFI ergonomics | GC pause risk | Toolchain maturity | Hiring pool | Ecosystem (Skia, GPU, async) |
|---|---|---|---|---|---|---|---|
| Rust | ++ | ++ | + | none | ++ | + | ++ |
| C++ | ++ | −− | ++ | none | ++ | ++ | ++ |
| Zig | ++ | + | ++ | none | − | − | + |
| Swift | + | + | + | refcount jitter | + | + | 0 (Linux/Win weak) |
| .NET AOT | + | + | 0 | tail-latency spikes | + | ++ | 0 |

**Deep dive.**

The case for Rust is not "memory safety" alone — it is that Rust gives you C++-equivalent codegen *and* a borrow-checker that prevents the precise bug class that haunts long-running native UI processes: dangling pointers across thread/IPC boundaries. A renderer mutates the scene graph from one thread, the layout engine reads it from another, the JS host serializes a snapshot from a third. In C++ this is hand-disciplined `shared_ptr` plus mutex; one missed `lock_guard` and you ship a heisenbug that reproes one in ten thousand frame swaps. Rust forbids it at compile time by encoding "shared and mutable cannot coexist" in the type system. The cost is that some patterns (graph cycles, doubly-linked lists, observer chains) require `Arc<Mutex>` or `unsafe` — measurable but bounded.

C++ remains the only language whose ecosystem fully covers what Carbon needs at the same depth — Skia, ICU, V8, ANGLE, Crashpad, all written in it. Rust closes the gap via `cxx`/`autocxx` and curated `-safe` wrappers (`skia-safe`, `tokio`, `wgpu`). The compile-time tax is real: a clean Rust workspace of Carbon's expected size will hit 90–180 s incremental builds without `sccache` and `mold`. C++ with PCH and `ccache` lands closer to 30 s. That difference is paid daily; mitigations include feature gates, `cargo-chef`, and `rust-analyzer` configured with `cargo check`-only on save.

Zig is the dark horse. Its zero-cost C interop is genuinely zero-cost (no header re-parsing tax — `@cImport` runs Clang once and caches), and its compile-time semantics let you generate serializers without macros. The reason it loses here is not technical merit but ecosystem depth: skia-safe equivalents do not exist for Zig, and you would be writing the GPU bring-up yourself. The Carbon SDK already supports Zig as a *plugin* language, which is the right place for it.

Swift's Linux/Windows story has improved (Swift 6, server work, no-Foundation embedded) but `Skia + cross-OS windowing + plugin ABI` is years off being first-class. .NET AOT is the only candidate with a serious GC, and even with the new server GC tuned for low-latency, P99 pause times are 1–3 ms — not catastrophic, but visible at 144 Hz where the entire frame budget is 6.94 ms.

The deciding axis for a UI runtime is **tail latency under churn**: peak fps does not matter if the 99.9th percentile frame drops because of a stop-the-world pause or a heap fragmentation cascade. Rust + mimalloc + `panic=abort` + careful `Arc` ownership gives you a frame-time histogram with no tail. That is the actual product.

**Verdict.** **Rust.** Flips only if the team is C++-deep and the dev-loop tax of Rust outweighs the safety dividend; even then, the FFI-to-JS layer (rQuickJS, plugin v-tables) makes Rust's lifetime annotations net-positive.

**Confidence.** High. **Rank.** ★★★★★

---

## D-002 — Async runtime in host

**Decision.** Which async runtime drives plugin tasks, IPC, and IO inside the host?

**Options.** Tokio (multi-thread), `async-std`, `smol`, custom executor on top of `mio`.

**Tradeoff matrix.**

| Option | Perf | Ecosystem | Frame-loop friendliness | Docs / OSS pull | Footprint |
|---|---|---|---|---|---|
| Tokio MT | ++ | ++ | + (separate UI thread) | ++ | + |
| Tokio current-thread | + | ++ | ++ | ++ | + |
| async-std | + | − (eclipsed) | + | 0 | + |
| smol | + | + | + | + | ++ |
| custom | depends | −− | ++ | n/a | ++ |

**Deep dive.**

Tokio dominates because it has paid the cost of every edge case: stack-pinned futures, `LocalSet` for `!Send` work, cooperative yielding, the `tracing` integration, the `tokio-uring` linux fast-path, the named-pipe Windows codepaths. Carbon has plugin RPC, network IO, file IO, IPC — all of which already have first-party Tokio bindings. Rolling a custom executor saves 80 KB of binary and costs you the next eight years of edge-case bug fixes.

The interesting choice is multi-thread vs current-thread. The UI thread itself must *not* run a multi-thread reactor (the reactor's worker threads would steal frame time). The right shape is: **one current-thread Tokio runtime pinned to the UI thread for tiny UI-adjacent tasks** (frame timers, scheduler microtasks) and **a separate multi-thread runtime for plugin work and IO**. Cross-runtime communication is via channels — never `block_on` from one to the other.

`smol` is genuinely lighter and has a clean executor abstraction; if Carbon ever needed to be sub-megabyte (an embed-in-other-app scenario), smol would be the fallback. `async-std` has lost its maintainer momentum; the API is great, but staying current with the ecosystem means tracking Tokio anyway.

**Verdict.** **Tokio MT for plugin/IO; current-thread Tokio on the UI thread.** Flips if Carbon ever ships an embeddable mini-runtime — then `smol`.

**Confidence.** High. **Rank.** ★★★★

---

## D-003 — Build system

**Decision.** How is the host (and its native plugins) built, versioned, and shipped?

**Options.** Cargo workspace; Bazel; Buck2; CMake glue; Nix.

**Tradeoff matrix.**

| Option | Onboarding | Reproducibility | Cross-language | Caching | Carbon fit |
|---|---|---|---|---|---|
| Cargo workspace | ++ | + | − | + (sccache) | ++ |
| Bazel | −− | ++ | ++ | ++ (RBE) | − |
| Buck2 | − | ++ | ++ | ++ | 0 |
| CMake | + | 0 | + | 0 | − |
| Nix | − | ++ | ++ | + | 0 |

**Deep dive.**

Bazel and Buck2 are the right answer if you have 200 engineers and a build cluster. Cargo is the right answer if you have 2–20 engineers and a CI box. Cargo's incremental compilation is now genuinely good (rustc's MIR-based query system reuses crates that haven't changed), and `cargo-chef` plus `sccache` (S3 backend) gives you cross-machine caching cheaply. The pain point Cargo cannot solve is *cross-language* builds: when you need to compile Skia (C++), HarfBuzz (C++), and Rust together, you end up using `cmake-rs` or `cc-rs` from `build.rs`, which is fine for vendored deps but breaks down at scale.

Mitigation: keep the C++ deps to a fixed set (Skia, ICU, HarfBuzz already-shipped-in-Skia, Crashpad), vendor them as git submodules with pinned commits, and hide the build behind `skia-safe` / `crashpad-rs` style crates that already do the cmake invocation.

**Verdict.** **Cargo workspace with vendored C++ deps via existing -safe crates.** Flips at ~50 engineers or when the C++ dep count exceeds 6 — at that scale, Buck2 becomes worth the migration.

**Confidence.** High. **Rank.** ★★

---

## D-005 — FFI surface stability

**Decision.** What is the shape of the host ↔ plugin and host ↔ JS FFI?

**Options.**

- **Versioned v-table** (one struct of fn pointers, ABI-versioned).
- **Symbol-per-call `extern "C"`** (each capability a named export looked up via `dlsym`).
- **Wasm Component Model** (long-term v2 path, not a v1 option).

**Tradeoff matrix.**

| Option | Forward compat | Backward compat | Per-call cost | Discoverability | Versioning ergonomics |
|---|---|---|---|---|---|
| v-table | ++ | ++ | one indirect call | + | ++ |
| `extern "C"` per call | − | + | direct call | ++ | − |
| Wasm Component | ++ | ++ | bigger | ++ | ++ |

**Deep dive.**

The v-table pattern (think Win32 `IUnknown`, COM, Linux `vfs_operations`, FUSE) wins because of how shared-library ABIs actually work. When a plugin is dlopen'd, every direct call to a host function from the plugin is bound at load time via the procedure-linkage table (PLT). Adding a new host function is fine — old plugins simply don't call it. *Removing* one breaks ABI immediately. With a v-table, you control the layout: appending fields with a version-gate header lets you grow capability safely. Old plugins read fields up to their declared ABI version; new plugins read the new fields. Skia, Vulkan, and Metal all do this for the same reason.

The *cost* of one indirect call is, in modern microarchitectures with branch-target buffers, identical to a direct call as long as the BTB hits — which it always does for a hot v-table dispatch. The real cost is that the v-table struct must never be reordered, only appended; you trade one design discipline for ABI freedom.

Carbon's SDK already specifies this (see `SDK/ARCHITECTURE.md` §3 and `docs/01-plugin-abi.md`). The decision to lock now is the *versioning grammar*: ABI version is `(major, minor)`; minor bumps append, major bumps reorder; the host refuses to load any plugin whose declared ABI is newer than the host's; the plugin refuses to init if the host is older than its required minor.

**Verdict.** **Versioned v-table, semver-gated, host-rejects-newer.** Flips never for v1; v2 may add a parallel WASM Component path which has its own ABI story.

**Confidence.** High. **Rank.** ★★★★★

---

## D-006 — Panic policy

**Decision.** What does the Rust host do on `panic!`?

**Options.** `panic=abort` (release), `panic=unwind` (release), mixed (unwind in debug, abort in release).

**Tradeoff matrix.**

| Option | Binary size | Frame-time | Crash report quality | Recovery from plugin panic |
|---|---|---|---|---|
| `panic=abort` | smaller (no landing pads) | faster (no unwind tables) | crash dump | none in-process |
| `panic=unwind` | larger | slower hot paths | catch_unwind possible | possible |
| mixed | best of both | dev parity ok | dev parity ok | release-only abort |

**Deep dive.**

`panic=unwind` adds landing pads and DWARF unwind metadata to every function that *might* panic — which in Rust is most of them. The Itanium-ABI exception machinery costs almost nothing on the happy path (cold metadata) but blows up binary size and limits inlining (the optimizer must respect that a callee may unwind). `panic=abort` strips this and the runtime simply calls `abort(3)` on panic — the kernel kills the process, and the OS's crash handler (Crashpad in Carbon) writes a minidump.

The temptation is to use unwind so plugins can panic without taking down the host. This is a trap: a Rust plugin compiled with `panic=unwind` calling into a host compiled with `panic=abort` (or vice versa) is undefined behavior the moment a panic crosses the FFI boundary. The correct discipline is `panic=abort` on both sides, and inside each plugin command handler wrap the work in `std::panic::catch_unwind` *if and only if* the plugin is also compiled with unwind. The cleaner answer is: **plugins compile with `abort`, panics in plugin code kill the host, and the watchdog supervisor restarts**. This is the same shape as Erlang's "let it crash" — and it pairs naturally with state preservation via the `Persist` trait.

**Verdict.** **`panic=abort` host and plugins, watchdog supervisor restarts.** Flips only if Carbon ever needs to host fully untrusted Rust code in-process — but at that point WASM is the right answer.

**Confidence.** High. **Rank.** ★★★★

---

## D-008 — Embedding native deps

**Decision.** How does Carbon manage Skia, HarfBuzz, ICU, OpenSSL/BoringSSL?

**Options.** Vendored submodules with pinned commits; system libraries; package-manager-fetched (vcpkg/conan); Nix store.

**Tradeoff matrix.**

| Option | Reproducibility | Build time | Binary size | Patchability | Distribution |
|---|---|---|---|---|---|
| Vendored | ++ | − (long initial) | controllable | ++ | ++ |
| System | − | ++ | smallest | − | OS-dependent |
| vcpkg/conan | + | + | controllable | + | + |
| Nix | ++ | + | controllable | ++ | Nix-only |

**Deep dive.**

Skia ships its own copies of HarfBuzz, ICU, and a chunk of FreeType because trying to align with system versions is a catalog of suffering: distros ship 2.x ICU, your Skia commit needs 3.x, and the symbol versioning collides at runtime in ways that take a week to debug. Vendoring Skia at a pinned commit (and shipping its embedded deps) is the only path that works across macOS / Windows / Linux / iOS / Android with the same source.

The cost is a 1–3 GB build directory and a 30–60 minute first-time `cargo build` (Skia's GN build is what dominates). Mitigations: pre-built Skia binaries (`skia-safe` provides them for Tier-1 targets), `sccache` shared with CI, and a `carbon-deps` workspace member that everyone depends on so the build-once-cache-forever pattern works.

**Verdict.** **Vendored submodules, pinned commits, pre-built binaries on Tier-1.** Flips never.

**Confidence.** High. **Rank.** ★★★

---

## D-010 — LTO and codegen-units

**Decision.** Release-mode codegen settings.

**Options.** `lto=off` + `codegen-units=16`; `lto=thin` + `codegen-units=1`; `lto=fat` + `codegen-units=1`.

**Tradeoff matrix.**

| Option | Build time (release) | Runtime perf | Binary size |
|---|---|---|---|
| off / 16 cgu | +++ (fastest) | − | + |
| thin / 1 cgu | + | + | + |
| fat / 1 cgu | −− (slow) | ++ | ++ |

**Deep dive.**

LTO matters for Carbon because the hot path crosses many crates: `solid-rs → carbon-scheduler → carbon-scene → skia-safe → skia`. Without LTO, none of these inline across crate boundaries, and the optimizer cannot specialize generic monomorphizations. Thin LTO does most of the win at modest cost; fat LTO buys an extra 3–7% for a 4–10× build-time hit. For a daily-deployed CLI you would never pay for fat LTO; for a runtime that ships to millions of users and where startup matters, fat LTO at release time is justified.

A subtler point: `codegen-units=1` lets `rustc` see all the IR for the crate before passing to LLVM, enabling whole-crate optimizations even without LTO. The interaction between `codegen-units=1` and `incremental=true` is unfortunate — incremental requires multiple cgus — so the policy is `codegen-units=1` only on release builds.

**Verdict.** **`lto=fat`, `codegen-units=1`, `panic=abort` on release builds.** `thin`, `16` on dev. Flips only if release build time becomes a CI bottleneck (>30 min); at that point switch to thin and accept the 3% perf loss.

**Confidence.** Medium. **Rank.** ★★★

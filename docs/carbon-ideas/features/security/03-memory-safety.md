# 03 - Memory Safety Beyond Rust

## What it is

Rust eliminates the most common memory-safety bugs by construction:
use-after-free, double-free, data races on mutable data, OOB writes
through safe APIs. It does not eliminate everything. The remaining
attack surface is `unsafe` blocks, FFI to non-Rust code (Skia, system
libraries, plugin cdylibs), logic bugs that survive the type system
(integer overflow in release builds, panics that leak), and side
channels (`03` is for memory; `15` covers side channels).

Modern hardware and OS mitigations provide a defense-in-depth layer
that catches what slips past the type system. This document covers
which to enable, how to enable them, and what each one actually
buys you.

## Threat model

Two attackers. First, the local attacker who has reached arbitrary
read or write through a memory-safety bug in `unsafe` code, in a C/C++
dependency (Skia, FreeType, libwebp, libpng, ICU, the system loader),
or in a plugin written in Zig/C. Their goal is to escalate from a
controlled corruption primitive (heap overflow, type confusion, UAF)
to control flow hijack or data-only attack.

Second, the supply-chain attacker who shipped a compromised dependency
(see `04-supply-chain.md`); the mitigations in this document raise the
exploitation cost even when the developer's audit missed something.

## Why it matters

The base rate of CVEs in image, font, and archive parsers in 2024-2025
is unchanged from 2010 - libwebp's CVE-2023-4863 (BLASTPASS) was a
zero-day that hit every Chromium-derived browser and every Electron
app. Skia itself has had ~150 CVEs since 2014. Rust does nothing for
this code. Hardware mitigations do.

Tauri inherits the platform webview's mitigations. Electron inherits
Chromium's. A Rust-host framework that does not opt in explicitly
gets the OS defaults, which are uneven. Carbon should opt in to
everything available on every platform.

## Implementation in Carbon

### Compile-time

| Setting | Cargo / linker flags |
|---|---|
| Stack canaries | `-Z stack-protector=strong` (nightly) or accept LLVM defaults |
| Position-independent | `-C relocation-model=pic` (default for cdylibs) |
| Full RELRO + BIND_NOW | `-C link-arg=-Wl,-z,relro,-z,now` |
| Forward-edge CFI (LLVM) | `-Z sanitizer=cfi -C lto=fat` |
| Backward-edge: shadow stack | `-Z sanitizer=shadow-call-stack` (aarch64) |
| W^X | `-C link-arg=-Wl,-z,noexecstack` |
| ASLR (Windows DYNAMICBASE) | linker default; verify with `dumpbin /headers` |
| Control Flow Guard (Windows) | `-C control-flow-guard=yes` |
| Intel CET shadow stack | `-C link-arg=-Wl,-z,shstk -C link-arg=-Wl,-z,ibt` |
| Stack clash | `-C link-arg=-fstack-clash-protection` (clang/gcc deps) |

For Skia and other C++ deps, the host build wraps them with the same
flags via the cmake/gn shim. For the C ABI plugins, document the
required compile flags in `SDK/docs/01-plugin-abi.md` and reject
plugins at load time whose ELF/PE headers do not advertise the
expected mitigations.

### Runtime

- **MTE (ARMv8.5 Memory Tagging)**: on supporting Apple Silicon (M3+)
  and Pixel 8+, allocate plugin process memory with `PROT_MTE`; the
  hardware tags every 16-byte granule with a 4-bit tag, and every
  load/store checks. Catches use-after-free and OOB at hardware
  speed. ~5-15% perf overhead.
- **PAC (ARMv8.3 Pointer Authentication)**: signs return addresses
  and indirect pointers with a kernel-derived key. Nullifies most
  ROP. Apple Silicon enables it by default; on Linux ARM, opt in
  with `-mbranch-protection=standard`.
- **Intel CET (Shadow Stack + IBT)**: Windows 11 22H2 enables shadow
  stacks for processes that opt in; `Set-ProcessMitigation -Name
  carbon.exe -Enable UserShadowStack`. On Linux 6.6+ with glibc 2.39,
  enable per-process via `PR_SET_SHADOW_STACK_STATUS`.
- **W^X enforcement**: never `mmap` with PROT_WRITE | PROT_EXEC.
  rQuickJS does not JIT, so this is naturally satisfied. Document
  the policy and add a runtime check that walks `/proc/self/maps`
  on Linux at boot to verify.
- **High-entropy ASLR**: `personality(ADDR_NO_RANDOMIZE)` is never
  set; on macOS verify the binary is signed with the
  `com.apple.security.aslr` flag (default for hardened runtime).
  Linux: `vm.mmap_rnd_bits` should be 32 on x86_64; if it is 28,
  warn at startup.

### Allocator

The default Rust allocator is the system allocator: glibc malloc, OS
HeapAlloc, or system_malloc. None of these are hardened. Replace
with a hardened allocator everywhere user-controlled bytes land:

| Allocator | Properties | Cost |
|---|---|---|
| scudo | Linux/Android default; fastbins removed; free-list quarantine; tagged buckets | ~5% |
| mimalloc-secure | secure mode flag; canaries; randomized free list | ~3-8% |
| hardened_malloc (GrapheneOS) | strongest; size-class isolation; guard pages between regions | ~10-20% |
| PartitionAlloc (Chromium) | per-component partitions; type isolation | ~5% |

Recommendation: ship `scudo` on Linux and Android, `mimalloc-secure`
on Windows, and the macOS system allocator (which has its own
hardening) on Apple platforms. For high-risk parsers (image, font,
archive), put them in their own partition with PartitionAlloc-style
isolation if running tier 2 sandbox; otherwise use guard-page-rich
allocators for the buffers they touch.

### GWP-ASan

Probabilistic heap canary system. Roughly 1 in 4000 allocations is
placed on a guard page. Crashes when an OOB read or UAF hits the
guarded slot. Costs less than 1% perf, surfaces ~0.1% of bugs in
production. Chromium and Android both ship it. Wire it into Carbon
crash reports under the telemetry opt-in. Implementation: `gwp-asan`
crate or call into LLVM's runtime.

### unsafe discipline

Even Rust code has `unsafe` for FFI and perf. The standard:

- Allowlist `unsafe` per module via `#![deny(unsafe_code)]` at the
  crate root and `#[allow(unsafe_code)]` only in named modules.
- Every `unsafe` block has a `// SAFETY:` comment that names every
  invariant being relied on. Enforce with `clippy::undocumented_unsafe_blocks`.
- Every `unsafe fn` is private or carries a `# Safety` doc section.
- CI runs `cargo geiger` and reports unsafe-line count per crate;
  fail the build if it grows on a non-FFI PR.
- `cargo miri` runs the test suite under MIRI weekly; flag UB.

### Fuzzing

Every parser, every IPC entry point, every public API that takes
caller-supplied bytes:

- `cargo-fuzz` (libfuzzer) for unit-level.
- `afl.rs` for path coverage where libfuzzer plateaus.
- Coverage-guided fuzzing in CI per PR; full corpus runs nightly.
- Crashes get a regression test in the corpus.
- For Skia and FreeType, run upstream's fuzzers on the pinned version
  and apply patches before releasing.

## Costs

Compile-time mitigations are essentially free at runtime; the main
cost is binary size (CFI + LTO grows binaries 10-30%) and link time.
Hardware mitigations are 5-15% in the workloads they're enabled for;
that's a fixed budget item. Hardened allocators run 5-20% but only
matter on the allocator hot path.

Developer complexity is real - debugging an MTE crash or a CET
violation is harder than a normal segfault. Invest in tooling:
ship a debug build with the mitigations off but the same layout, and
a minidump reader that decodes MTE/CET signal info.

## Failure modes

- A dependency that does not compile with CFI; you either lose CFI
  for the whole binary or you exclude that dep from the CFI lattice
  with `--no-cfi-cross-dso`. Document and review.
- Stack canaries do nothing against direct overwrites that skip the
  canary (heap-to-stack pivots, return-to-libc that does not pass
  through the function epilogue).
- ASLR with low entropy on 32-bit (we never ship 32-bit, but document
  the assertion).
- Shadow stack incompatibility with custom unwinders (some older
  C++ unwind paths). Test the crash handler under shadow stack.
- A plugin that ships its own statically-linked allocator that is not
  hardened; reject at load time by checking exported symbols, or
  document and signal in the plugin manifest.

## Prior art

- *Chromium PartitionAlloc* - the production reference for partitioned
  allocators. The PA-Everywhere migration in 2022 reduced UAFs
  exploitable in the renderer by an estimated 50%.
- *Android scudo* - hardened allocator now system-wide on Android 12+.
  GWP-ASan paired.
- *iOS hardened malloc family* - similar to scudo; details under the
  Apple security blog.
- *Windows 11 mitigation defaults* - CFG, CET, ACG, dynamic code
  prohibition. The defaults Carbon should adopt and exceed.
- *grapheneOS hardened_malloc* - the strongest off-the-shelf
  allocator. Worth using for the parser sandbox.
- *Apple PAC adoption* - mandatory on iOS 14+ and Apple Silicon Macs.
  Demonstrably reduced ROP-based exploitation.
- *MTE deployment in Pixel 8/9* - first mass-market MTE shipping; the
  shape Linux desktop will adopt as Snapdragon X laptops normalise it.
- *miri / kani* - Rust verification tools that catch unsafe UB before
  it ships.
- *EverParse / verified parsers* - see `16-formal-verification.md`.

## Concrete recommendations

1. Adopt every compile-time mitigation listed in the table; gate the
   release build on their presence with an automated post-link check.
2. Replace the system allocator with `scudo` (Linux/Android) and
   `mimalloc-secure` (Windows). Document the per-platform choice.
3. Enable PAC on Apple Silicon, MTE on supported hardware, CET on
   Windows 11 - via runtime opt-in calls in the host's `bootstrap()`.
4. Allowlist `unsafe`; require `// SAFETY:` comments; fail CI on
   undocumented unsafe.
5. Run `cargo fuzz` continuously on every parser entry point, with
   regressions added to the corpus on every crash.

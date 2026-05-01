# Choice: which global allocator?

The kernel uses Rust's default global allocator today, which on each platform is whatever the system provides — `malloc`/`free` from the C library. On Linux that's typically `glibc`'s ptmalloc2 (slow on multi-threaded workloads, well-known fragmentation issues). On macOS it's Apple's allocator (decent, less optimisation room). On Windows it's the Windows heap (mediocre, high overhead for small allocations).

For a UI framework with bursty per-frame allocation patterns — Taffy nodes being created per frame, scene-graph deltas, IPC envelopes, ephemeral closures from rquickjs — the default allocator is a real bottleneck. The Rust ecosystem has converged on a few well-known alternatives. The question is which one to use, in what mode, and where.

This file lays out the options. **It does not pre-decide.** Once you've picked, I'll wire it in.

## Background: why this matters

Rust programs with default allocators on Linux can spend 5–20% of their CPU time in `malloc`/`free` for allocation-heavy workloads. The number depends entirely on the workload — server-style "few allocations per request" is fine; UI-style "thousands of small per-frame allocations" is the bad case.

On modern allocators, that overhead drops to 1–5%. The savings vary by allocator and by workload, but the *direction* is consistent: any of jemalloc / mimalloc / mimalloc-secure / scudo is faster than the default on Linux. On macOS and Windows the gap is smaller (the system allocators are better tuned), but still present.

The cost is binary size — adding an allocator adds 30–250 KB depending on which one and what features. For carbon-native's 1.5 MB target, that's not free, but it's also not show-stopping.

## Option A: stick with system default

Pros:
- Zero binary cost.
- Zero migration cost.
- No surprise behavior (the system allocator is what the OS optimises for).
- Already works.

Cons:
- Slow on Linux for our workload pattern.
- Some platforms (uncommon Linux distros, embedded targets) have particularly bad defaults.
- We don't get the security benefits of hardened allocators.

When this is the right choice: if profiling (Tracy zones, `tracy-instrumentation.md`) shows allocator time is below 2% of frame budget. Until we have those zones, we don't know.

## Option B: mimalloc as global allocator

Microsoft's mimalloc is small (~30 KB binary), fast (typically the fastest in published benchmarks), and well-maintained.

Pros:
- 5–20% steady-state CPU win on Linux for bursty alloc patterns.
- ~30 KB binary cost (smallest of the modern alternatives).
- Drop-in: `#[global_allocator] static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;`. One line.
- Multithread-safe with great scaling.
- macOS and Windows benefits are smaller but real.

Cons:
- Slight startup overhead at process start (initialising the per-thread arenas). On the order of 100 microseconds. Lost in the noise of cold start.
- Not the platform default, so unfamiliar in profiling tools (heaptrack, valgrind, etc. need to learn its layout).
- Microsoft-maintained; some folks prefer non-vendor-aligned dependencies.

When this is the right choice: if profiling shows allocator time is the bottleneck, and we want one allocator everywhere with consistent perf characteristics. Most projects in this position pick mimalloc.

## Option C: jemalloc as global allocator

Facebook's (now Meta's) jemalloc is older and has different tradeoffs.

Pros:
- Battle-tested at very high scale (Facebook ran it for years).
- Mature debugging tools (heap profiling, etc.).
- Comparable perf to mimalloc on most workloads.

Cons:
- Larger: ~150–200 KB binary cost.
- Larger startup overhead than mimalloc.
- More configuration knobs (more places to tune, more places to get wrong).
- The Rust crate (`jemallocator`) is adequate but less actively maintained than mimalloc's.

When this is the right choice: if the project ever wants the heap-profiling tools jemalloc has, and the binary-size cost is acceptable. For carbon-native at 1.5 MB target, the size cost is harder to justify given mimalloc gives us most of the perf win at a fifth of the size.

## Option D: hardened allocator (mimalloc-secure or scudo)

A hardened allocator adds defense-in-depth against heap-corruption bugs (overflows, use-after-free, double-free) at the cost of some performance. mimalloc-secure is mimalloc with hardening features turned on; scudo is Google's hardened allocator (Android uses it).

Pros:
- Defense-in-depth against heap-corruption attacks.
- Catches some bugs that would otherwise corrupt silently.

Cons:
- Performance cost: 5–20% slower than the same allocator without hardening.
- Larger: 50–80 KB more for mimalloc-secure (~110 KB total), 100+ KB for scudo.
- For Rust-only code, hardening is largely redundant — Rust's borrow checker prevents the bugs hardened allocators catch.

When this is the right choice: in the kernel, almost never (Rust safety covers the threat). In *plugin threads* maybe, since plugins are written in C, C++, Zig, or Rust-with-unsafe — there's a real chance of heap corruption from a buggy plugin. But that's plugin-side, not kernel-side. And it's not v1 scope; it's `04-security-and-capabilities/` v2 territory.

## Option E: per-thread custom allocators

Allocate per-frame data from a `bumpalo::Bump` arena, reset at end of frame. Use the global allocator only for long-lived data.

Pros:
- Zero allocator overhead in the per-frame hot path. Allocations are pointer increments.
- The per-frame "transient" pattern is exactly what bumpalo is for.

Cons:
- Needs deliberate use site by site. Not a one-line change.
- Some Rust types (anything that holds an `Arc`, anything with a `Drop` impl that does work) can't go in a bump arena easily.
- Doesn't replace the global allocator; it's *in addition*. Still pick a global allocator separately.

When this is the right choice: in addition to picking a global allocator, in specific hot paths. The "per-frame work uses bumpalo" pattern is good design for a render loop. But it's not exclusive to a global allocator pick — you do both.

## What comparable projects do

- **Servo (the browser engine)**: jemalloc on every platform.
- **Discord's desktop app** (Electron): didn't have control over allocator, but their server backend runs jemalloc.
- **Firefox**: mimalloc on Windows, jemalloc historically on Linux/macOS, more recently moving everywhere to mimalloc.
- **Bun**: mimalloc.
- **Deno**: system default.
- **Tauri**: system default in v1, mimalloc as opt-in in v2.

Most modern projects pick mimalloc when they pick anything. The trend is clear.

## What the source material suggests

`carbon-ideas/features/performance/02-memory.md` recommends mimalloc. `carbon-ideas/bad practises/05-rust-coding-bad-practices.md§6` explicitly endorses it for "GUI patterns." The triage-synthesis archive (`_archive/00-triage-synthesis.md`) has it as a P0 commitment.

Almost no source material recommends jemalloc for our case; the main argument for jemalloc is "we have heaptrack workflows" which we don't.

## The question for you

You're picking three things, in three layers:

**(1) Global allocator choice**: A (system default), B (mimalloc), or C (jemalloc). My read: B is the obvious answer if you trust the published benchmarks and the source material's recommendation. A is acceptable until profiling proves a problem. C requires a specific reason (heap profiling), which we don't have.

**(2) Hardened allocator for plugin threads (v2 question, not v1)**: at v1, no. At v2, only if subprocess plugins land and need defense-in-depth. mimalloc-secure (D) is the right answer if/when. Don't pre-commit; revisit when subprocess sandboxing is on the table.

**(3) Bumpalo per-frame arena pattern (E)**: not exclusive to (1). Plan to introduce in hot paths regardless of which global allocator you pick. The per-frame allocation pattern in Taffy + scene-graph + paint is exactly what bumpalo solves. This is `16-performance-baselines/compile-time-flattening.md` territory.

The simplest answer: **(1) B + (2) defer + (3) yes, plan for it.** That's mimalloc + bumpalo. It's also what nearly every Rust project of similar shape ends up with. You'd be making the boring choice, which is usually right.

But the call is yours. Tell me your pick and I'll wire it in.

## Implementation if you pick mimalloc (option B)

It's literally one line in `runtimes/mini/src/main.rs`:

```rust
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
```

Plus a Cargo dependency:

```toml
mimalloc = { version = "0.1", default-features = false }
```

`default-features = false` skips the `secure` feature (we don't want it in the kernel). Binary cost: ~30 KB. Done.

Verification: run benchmarks before/after; see Tracy frame profile; document the gain. Expected: 5–15% steady-state CPU reduction on a busy frame, 0–5% on an idle frame.

## Open sub-questions

1. **Different allocator per-OS?** mimalloc on Linux, system default on macOS (where it's already good), mimalloc on Windows (where the default is bad). The complexity isn't worth it; mimalloc everywhere is simpler.
2. **Does the allocator choice affect the plugin ABI?** No. The kernel and plugins each set their own global allocator. Cross-DLL allocation goes through the `host_alloc` / `host_free` helpers (`03-plugin-system/abi-design.md`) which use the kernel's allocator.
3. **What about WASM target?** Different allocator entirely (wee_alloc or WASM's default). Not v1 scope; only matters if `13-web-migration/` ever ships.

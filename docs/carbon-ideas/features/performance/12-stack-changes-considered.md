# 12 — Stack Changes Considered

> Carbon's stack today is Rust + Skia + rQuickJS + custom binary IPC +
> Solid.js + custom JSX runtime + multi-language plugins via stable C
> ABI + capability permissions. This document goes component by
> component, asks "should we swap this," and gives a verdict. Verdicts
> are STAY, SWAP, or HYBRID, plus the conditions under which the
> verdict flips.

## Verdict legend

- **STAY**: current choice is right; the alternative does not pay for
  itself.
- **SWAP**: there is a strict improvement available now.
- **HYBRID**: keep the current default but add the alternative as an
  opt-in for the cases where it pays.

## Host language: Rust → Zig

| Aspect | Rust | Zig |
|---|---|---|
| Memory safety | Compile-time | Manual + runtime checks |
| Compile speed | Slow | 5–10× faster |
| Binary size | Reasonable | ~20% smaller |
| Comptime metaprogramming | Macros (limited) | First-class |
| Async story | Mature (tokio) | Async stable late 2025 |
| Crate ecosystem | Vast | Small |
| FFI to C | Excellent | Native (no bindgen) |
| Hiring | Easier | Harder |

**Verdict: STAY**. The memory-safety story is too valuable to give
up. Compile-speed pain is real but solvable with the workspace
discipline in `11-build-toolchain.md`. The Zig ecosystem isn't there
yet; Carbon would be writing more of its dependencies than it has
time for. **Flip condition**: Zig 1.0 ships with a robust async, the
ecosystem catches up around 2027–2028, *and* a Carbon team member
champions the rewrite.

## Renderer: Skia → Vello

| Aspect | Skia | Vello |
|---|---|---|
| Maturity | 20 years | 2 years |
| GPU model | Tessellation + raster | GPU-compute |
| Path-heavy scenes | Solid | 2–5× faster |
| Text shaping | Excellent | OK (relies on parley/cosmic-text) |
| Image decode | First-class | Delegates |
| Binary size | 8–15 MB | 2–3 MB |
| Driver compatibility | Excellent | Good |
| Shader jank | Yes (precompile mitigates) | None (compute) |
| Backend | Vulkan/Metal/D3D12/GL | wgpu (any modern API) |

**Verdict: HYBRID**. Vello is the future for pure 2D rendering and
its binary-size win matters for Carbon's "small, fast, native"
positioning. But Skia's text and image stacks are more battle-tested.
The hybrid: use Vello for shape/path/gradient rendering, keep Skia (or
direct integration of `cosmic-text` + `image` crate) for text and
image decoding. **Flip condition for full SWAP**: Vello reaches text
parity with Skia's `SkParagraph` and a major ship validates it. Until
then, hybrid is safest.

## Renderer: Skia → Impeller

Impeller is Flutter's Skia replacement. Precompiles all shaders at
engine build time, eliminating first-use jank. Targets Metal/Vulkan
natively.

**Verdict: STAY (Skia)**. Impeller is purpose-built for Flutter's
widget tree and Dart's concurrency model. It is not designed to be
embedded as a third-party renderer, the API is unstable, and the
licensing/distribution story is messy. The "no shader jank" advantage
is achievable in Skia by pre-compiling shaders at build time
(`SkSL`'s "skp" cache).

## JS engine: rQuickJS → ?

The Carbon team's biggest decision. rQuickJS is small, AOT-friendly,
single-threaded, no JIT, and has the smallest engine attack surface
of the contenders. The cost: ~10× slower steady-state JS than V8.

| Engine | Cold start | Steady-state | Binary size | JIT? | Notes |
|---|---|---|---|---|---|
| rQuickJS | < 5 ms | Reference (1×) | 700 KB | No | Current |
| Hermes | 10–20 ms | 2–4× | 2 MB | No (AOT bytecode) | RN proven |
| primjs | < 5 ms | 1.2–1.5× | 800 KB | No | ByteDance fork |
| Boa | ~10 ms | 0.5× | 3 MB | No (yet) | Pure Rust |
| JavaScriptCore | 30–50 ms | 8–10× | 25 MB | Yes | Apple's; massive |
| V8 isolate | 30–80 ms | 10–20× | 12 MB | Yes | Fastest; biggest |
| SpiderMonkey | 30–80 ms | 10–15× | 15 MB | Yes | Mozilla |

**Verdict: HYBRID — STAY on rQuickJS as default, opt-in to Hermes for
performance-sensitive apps.**

The honest argument: most app logic is thin coordination (DSL
constructs lower into native; signals push into the scene graph; layout
is in Rust; rendering is in Rust). The amount of JS that runs per
frame is small. rQuickJS's 1× is enough. When it isn't (a heavy data
transformation, a complex animation curve), Hermes ships precompiled
bytecode that runs 2–4× faster with comparable cold-start.

Don't go to V8/JavaScriptCore: cold-start cost dominates Carbon's
launch budget, binary size dominates the framework's value prop,
attack surface dominates the security story.

**Flip condition**: a measurable real-world Carbon app shows JS hot
paths consuming > 20% of the frame budget. Then SWAP to Hermes (or
primjs).

## Reactivity: Solid.js → Custom Char framework

Solid is excellent on the web but pays for DOM-isms even in
`solid-js/universal` mode: a separate reactive node tree alongside
the scene graph, string-keyed elements, no layout-aware reactivity,
no scheduler-coalesced plugin signals. The custom Char framework
designed in `framework/` addresses each of these directly.

**Verdict: SWAP** (long-term; Char is on the roadmap).

Estimated wins: 30–50% reduction in per-frame reactive overhead;
elimination of the two-tree-walk problem; layout dependencies become
expressible as derivations, killing layout thrash. The dev cost is
significant (writing a reactivity system is hard), but the design
notes already exist.

**Flip condition for STAY**: Solid 2.x lands a runtime with no
DOM-isms and a public extension point for layout-aware reactivity.
Unlikely.

## IPC protocol: custom binary → ?

The current binary protocol is bespoke. Alternatives, by zero-copy
discipline:

| Format | Encode | Decode | Zero-copy | Schema | Size |
|---|---|---|---|---|---|
| Custom binary | Hand-rolled | Hand-rolled | Possible | Yours | Smallest possible |
| MessagePack | Fast | Fast | No | Loose | Compact |
| postcard | Fast | Fast | No | serde | Compact |
| bincode | Fast | Fast | No | serde | Compact |
| FlatBuffers | Slow | Constant-time read | Yes | Schema | Slightly larger |
| Cap'n Proto | Slow | Constant-time read | Yes | Schema | Slightly larger |
| rkyv | Fast | Constant-time read | Yes | Rust-only | Compact |

**Verdict: HYBRID**. Use rkyv for the host↔plugin hot path (zero-copy
into pre-existing buffers, no allocation, no validation overhead in
trusted-process mode). Use postcard for the host↔JS bridge (smaller
size, no schema generator dependency). Keep MessagePack as the
external protocol if Carbon ever exposes one; it's the lingua franca.

The custom binary format is fine but reinvents wheel; the win is
small. **Flip condition for SWAP**: when the pain of maintaining the
hand-rolled codec exceeds the benefit of perfect control. That's a
"when," not an "if."

## Custom JSX runtime → keep custom

The custom JSX runtime that infers and emits Rust render calls is
Carbon's perf moat. The whole point of the framework is that JSX
doesn't go through `createElement` then a universal renderer mapping
strings to native nodes; it goes directly into typed Rust calls.
Nothing on the market does this.

**Verdict: STAY**. Aggressively. This is the differentiator.

## Linker

Already covered in `11-build-toolchain.md`. **Verdict: SWAP** to mold
(Linux), lld-link (Windows), default ld-prime (macOS 14+).

## Allocator: default → mimalloc?

| Allocator | RSS overhead | Throughput | Frag | Hardening |
|---|---|---|---|---|
| glibc malloc | Reference | Reference | Worst | None |
| jemalloc | -5–10% | +5–10% | Best | Some |
| mimalloc | -5–10% | +10–15% | Good | Recent (mi-malloc-secure) |
| snmalloc | similar | +5–10% | Good | Some |
| scudo | +5% | -5% | Good | Best (was Android default) |

**Verdict: SWAP** to mimalloc as default; offer scudo as a
hardening-build alternative.

mimalloc wins on throughput and RSS for typical Rust workloads. The
hardening flavor (scudo) costs ~5% throughput in exchange for
quarantine, randomization, and double-free detection — appropriate
for security-conscious deployments.

```rust
#[cfg(not(feature = "hardened"))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(feature = "hardened")]
#[global_allocator]
static ALLOC: scudo::GlobalScudoAllocator = scudo::GlobalScudoAllocator;
```

## Async runtime: tokio → smol / glommio / monoio?

| Runtime | Threading | I/O backend | Use case |
|---|---|---|---|
| tokio | Multi-threaded; work-stealing | epoll/kqueue/IOCP | General; default |
| smol | Lightweight | epoll/kqueue/IOCP | Smaller deps |
| glommio | Thread-per-core | io_uring | Linux-only; servers |
| monoio | Thread-per-core | io_uring | Linux-only; high-throughput |

**Verdict: STAY** (tokio).

For an app shell, the workload is bursty UI events and the occasional
network call. tokio's work-stealing scheduler matches this profile.
glommio/monoio are wins on Linux servers with persistent high-fanout
connections; that's not Carbon. smol saves ~200 KB binary but loses
ecosystem.

**Flip condition**: if Carbon ships a server-grade real-time
collaboration backend in the same binary, glommio becomes
interesting on Linux. Otherwise no.

## HTTP client: hyper → low-level direct?

Hyper is what `reqwest` is built on. It's well-engineered and unlikely
to be a bottleneck in a desktop app.

**Verdict: STAY**.

The win for "direct sockets" would be ~50–100 µs per request,
irrelevant against the network round trip. Hyper's connection
pooling, header parsing, and TLS integration are not worth
reimplementing.

## Logging: tracing → custom binary log?

`tokio-tracing` is the de facto standard. Its hot-path cost is ~50 ns
per logged event when filtered out, ~1 µs when emitted to a writer.
For per-frame events, that adds up.

**Verdict: HYBRID**. Use tracing for everything; add a custom binary
log channel only for per-frame events that need to ride the tracing
ecosystem (subscribers, OTel) but cannot afford the formatting cost.

A reasonable design: `binary_event!(EventId, args...)` macro that
writes a fixed-size record into a per-thread ringbuffer. A background
thread drains the ringbuffers, formats records as tracing events,
emits to subscribers. Hot path: ~10 ns; back-end cost amortised.

## Worker pool: rayon → custom?

Rayon's work-stealing is excellent for data parallelism (parallel
iteration, parallel reduce). For Carbon's "compute heavy thing on a
worker thread" use case, it's overkill: you don't need a global pool;
you want explicit thread management.

**Verdict: HYBRID**. Use rayon for any computation that wants
data-parallel semantics (Skia's parallel layer rendering, batch image
decode). Use a custom dedicated thread pool for the worker-fn
construct in the DSL — those threads have specific lifetimes and
CPU-affinity needs.

## DNS: getaddrinfo → hickory-dns

Already verdict'd in `10-networking.md`. **Verdict: SWAP** to
hickory-dns.

## TLS: native-tls / rustls

Already verdict'd. **Verdict: SWAP** to rustls everywhere.

## Build cache: rebuild from source → sccache

Already covered. **Verdict: SWAP** to sccache for both local dev and
CI.

## Framework choice for the dev server: Vite

**Verdict: SWAP** to Vite + reactivity-aware HMR.

## CI: GitHub Actions → ?

Out of scope for performance dossier; the CI choice is operational.
**Verdict: STAY** (GitHub Actions; no perf reason to leave).

## 2x2: priority of the above

```
                LOW EFFORT                    HIGH EFFORT
            +--------------------+--------------------+
HIGH IMPACT | mold linker        | Char reactivity    |
            | mimalloc           | Hermes (when needed)|
            | sccache            | Vello renderer     |
            | tokio→stay         | rkyv IPC hot path  |
            | rustls             |                    |
            +--------------------+--------------------+
LOW IMPACT  | hickory-dns        | Zig rewrite        |
            | binary-log channel | smol switch        |
            | dev profile tweaks | Custom HTTP client |
            +--------------------+--------------------+
```

## Seven highest-leverage actions, in order

1. **Switch the linker to mold/lld**. One config line. 4–25× link
   time reduction. The single biggest dev-loop win available.
2. **Switch the allocator to mimalloc**. One line of code.
   ~10–15% steady-state CPU win.
3. **Adopt `sccache`**. 30 minutes of setup. 60–90% cache hit on
   warm rebuilds.
4. **Set `dev.package."*".opt-level = 1`**. One line. ~20% faster
   incremental builds.
5. **Implement reactivity-aware HMR**. ~1 month of work.
   Edit-to-pixel goes from 2–5 s to 200 ms — the dev experience
   transformation.
6. **Implement plugin hot-reload via dylib swap with Persist**.
   ~1 week of work. App-restart cycle goes from 5 s to 80 ms.
7. **Migrate to rustls + hickory-dns**. ~2 weeks of work. Smaller
   binary, more control, no openssl CVE treadmill.

Items 1–4 take an afternoon and recover days of accumulated build
time per developer per month. Items 5–7 are the strategic
investments that compound for years.

# Carbon Architecture Decision Dossier

A comparative study of every non-trivial architectural choice that shapes Carbon: a from-scratch native-app framework written in TypeScript on top of a Rust + Skia host, with a Solid-derived reactive layer that emits scene-graph mutations directly (no DOM, no webview, no Chromium). The aim is twofold: pick winners, and use the picking to teach how the underlying machinery — kernels, caches, GPUs, ABIs — actually behaves.

## How to read this

Each file in this folder collects 5–10 self-contained comparisons. A comparison is structured as:

- **Decision** — one sentence framing the tradeoff.
- **Options** — only viable candidates; obvious losers are pruned.
- **Tradeoff matrix** — rows are options, columns are axes (Perf, Memory, Startup, Dev-speed, Security, Portability, Maturity, Ops complexity). Scale: `++` strong win, `+` win, `0` neutral, `−` cost, `−−` strong cost.
- **Deep dive** — why the winner wins, mechanism by mechanism.
- **Verdict for Carbon** — the pick, with the conditions under which it flips.
- **Confidence** and **Rank** (★ to ★★★★★, where five stars means "lock this in before anything depends on the answer").

The decision register at the bottom of this file lets you scan all 100+ choices in a single table.

## Executive summary

Carbon's competitive position rests on five load-bearing decisions: **Rust as host** (D-001), **Skia as renderer** (D-040), **rQuickJS as JS engine** (D-070), **Solid-derived fine-grained reactivity over a DOM-less scene graph** (D-053), and **C-ABI dynamic-library plugins behind a capability system** (D-090, D-110). Together they trade Chromium's compatibility for cold-start under 120 ms, a single-digit-megabyte runtime, and an OS-level sandbox that is *derived from source* rather than hand-written.

The next ring of decisions — process/window topology (D-016), GPU command encoding (D-049), memory allocator (D-031), IPC framing (D-100) — exists to keep the headline numbers honest under load. The third ring — TUF for updates (D-145), rustls for TLS (D-138), Taffy for layout (D-064), io_uring on Linux (D-103) — chases incremental wins that compound across years.

A handful of choices are deliberately *deferred*: WASM plugin tier, JIT in the JS engine, multi-process site isolation. Each is a one-way door dressed up as a feature; the right move is to pin the v1 architecture so that v2 can adopt them without re-platforming. The last 10% of the document (testing, error handling, observability) is where the framework either becomes maintainable or becomes a tarball of regret. Treat it with the same seriousness as the renderer.

The 10 most consequential decisions to lock first are listed at the end of this file under **Lock-first list**.

---

## Files

| File | Topic |
|---|---|
| `01-host-and-language.md` | Host language and runtime substrate |
| `02-process-and-window-model.md` | Process topology, window isolation, GPU process |
| `03-threading-and-concurrency.md` | Executor, channels, scheduling shape |
| `04-memory-and-allocation.md` | Allocators, scene-graph ownership, handles |
| `05-rendering-and-gpu.md` | Skia vs alternatives, command encoding, damage |
| `06-reactivity-and-scheduling.md` | Signal model, batching, frame alignment |
| `07-layout.md` | Layout engine, threading, dependency tracking |
| `08-js-engine-and-runtime.md` | JS engine, bytecode, realm topology |
| `09-dsl-and-build-pipeline.md` | Babel/SWC, bundler, HMR design |
| `10-plugin-model.md` | Loading mechanism, manifest format, hot reload |
| `11-ipc-and-messaging.md` | Transport, framing, codec, capability tokens |
| `12-permissions-and-security-arch.md` | Capability shape, manifest semantics, sandboxing |
| `13-storage-and-persistence.md` | KV/SQL choice, schema management, sync model |
| `14-networking.md` | TLS stack, HTTP client, transport defaults |
| `15-update-and-distribution.md` | Update protocol, delta, signing |
| `16-devtools-and-observability.md` | Tracing, metrics, devtools wire format |
| `17-error-handling-and-failure-modes.md` | Error type, panic policy, crash reporting |
| `18-asset-pipeline.md` | Bundling, addressing, lazy loading |
| `19-multi-platform-strategy.md` | Per-OS native dialogs, packaging, integration |
| `20-testing-and-validation.md` | Render snapshot, GPU CI, plugin harness |

---

## Decision register

Single-table view: the recommendation column is opinionated and matches the verdict in the source file. Rank/Confidence shorthand: `★★★★★` = lock first, `H/M/L` = High/Medium/Low confidence.

| ID | Topic | Recommendation | Rank | Confidence |
|---|---|---|---|---|
| D-001 | Host language | Rust | ★★★★★ | H |
| D-002 | Async runtime in host | Tokio multi-thread | ★★★★ | H |
| D-003 | Build system (Rust) | Cargo + workspaces | ★★ | H |
| D-004 | Edition / MSRV policy | Edition 2021, MSRV N-2 | ★★ | M |
| D-005 | FFI surface stability | C ABI v-table, versioned | ★★★★★ | H |
| D-006 | Panic policy | `panic=abort` release | ★★★★ | H |
| D-007 | Cross-compilation toolchain | `cargo zigbuild` for Linux/Win | ★★★ | M |
| D-008 | Embedding native deps | Vendored, pinned, audited | ★★★ | H |
| D-009 | Symbol visibility | `-fvisibility=hidden` + explicit `pub extern` | ★★★ | H |
| D-010 | LTO and codegen-units | Thin LTO + 1 cgu release | ★★★ | M |
| D-015 | Process model | Single host process, multi-thread | ★★★★★ | M |
| D-016 | Window model | Multi-window, shared host, lazy GPU surfaces | ★★★★★ | M |
| D-017 | GPU process isolation | Inline (same process) for v1, plan v2 split | ★★★★ | M |
| D-018 | Plugin process model | In-process dylib v1, WASM tier v2 | ★★★★★ | H |
| D-019 | Window-to-thread mapping | One UI thread per window, shared workers | ★★★★ | M |
| D-020 | Crash isolation strategy | Watchdog supervisor + crashpad | ★★★ | M |
| D-021 | Subprocess for untrusted plugins | Opt-in spawn, shared mem reply channel | ★★★ | M |
| D-022 | Headless/server windows | First-class `OffscreenWindow` type | ★★ | M |
| D-025 | Executor topology | Tokio multi-thread, work-stealing | ★★★★★ | H |
| D-026 | Channel library | `flume` for sync/async, `crossbeam` for SPSC | ★★★ | H |
| D-027 | UI thread shape | One UI thread, frame-aligned scheduler | ★★★★★ | H |
| D-028 | Worker-pool sizing | `num_cpus - 1`, capped at 8 by default | ★★ | M |
| D-029 | Cancellation primitive | `tokio_util::CancellationToken` | ★★★ | H |
| D-030 | Blocking IO policy | `spawn_blocking`, separate small pool | ★★★ | H |
| D-031 | Allocator | mimalloc (default), opt-out flag | ★★★★ | H |
| D-032 | Scene-graph ownership | Slotmap of `Arc<Node>` with handles | ★★★★★ | M |
| D-033 | Reference counting | `Arc` for cross-thread, `Rc` only TS-bound | ★★★ | H |
| D-034 | Frame arena allocator | `bumpalo` reset per frame | ★★★★ | H |
| D-035 | Small-vector usage | `smallvec<[T;N]>` for hot paths | ★★ | H |
| D-036 | String handling | `compact_str` for short, `Arc<str>` for shared | ★★ | M |
| D-037 | Memory pressure handling | `system-info` crate, soft GC of caches | ★★ | M |
| D-038 | Hash map | `ahash` default, `std::HashMap` for security | ★★ | H |
| D-040 | Renderer | Skia via `skia-safe` | ★★★★★ | H |
| D-041 | GPU API | Metal/D3D12/Vulkan via Skia GANESH then GRAPHITE | ★★★★ | M |
| D-042 | Scene-graph shape | Retained, immutable nodes, structural sharing | ★★★★★ | M |
| D-043 | Damage tracking | Rect-list dirty regions + tile invalidation | ★★★★ | M |
| D-044 | Tiling | Off — full-frame redraw with damage clip | ★★★ | M |
| D-045 | Text shaping | HarfBuzz via Skia, ICU for bidi | ★★★ | H |
| D-046 | Image decode | `image` crate + threaded decode pool | ★★ | H |
| D-047 | Color management | sRGB linear pipeline, opt-in P3/HDR | ★★★ | M |
| D-048 | Vsync model | Adaptive sync via OS compositor APIs | ★★★ | M |
| D-049 | GPU command encoding | Per-frame builder, no persistent buffers v1 | ★★★ | M |
| D-050 | Subpixel/AA | LCD when DPI<1.5, grayscale otherwise | ★★ | M |
| D-051 | Reactivity model | Fine-grained signals (Solid-style) | ★★★★★ | H |
| D-052 | Dependency tracking | Push (signal-driven), with pull for derivations | ★★★★ | H |
| D-053 | Effect scheduling | Microtask within tick, frame for paint | ★★★★ | H |
| D-054 | Cross-thread signals | Coalesced ring buffer, drained on UI tick | ★★★★ | M |
| D-055 | Persistent computation graph | Yes — recreate only on structural change | ★★★ | M |
| D-056 | Memo cache | Per-effect, GC-with-owner | ★★ | H |
| D-057 | Async derivations | `Suspense`-style with placeholder + fallback | ★★ | M |
| D-058 | Selector pattern | Built-in `selector(fn)` returning equality-stable | ★★ | H |
| D-060 | Layout engine | Taffy | ★★★★ | H |
| D-061 | Layout threading | Same thread as commit; off-thread pre-pass for big trees | ★★★ | M |
| D-062 | Layout caching | Per-node measure cache keyed by constraint hash | ★★★ | H |
| D-063 | Dependency tracking | Layout deps as signals, observed by reactivity | ★★★★ | M |
| D-064 | Flexbox vs grid | Both first-class, subgrid v2 | ★★ | H |
| D-065 | Constraint solver | None v1; consider Cassowary for advanced cases v2 | ★★ | M |
| D-066 | Logical vs physical units | Logical (DIPs), with explicit `px` escape hatch | ★★ | H |
| D-070 | JS engine | rQuickJS (QuickJS-NG) | ★★★★★ | H |
| D-071 | Bytecode strategy | AOT compile, mmap-load, lazy parse fallback | ★★★★★ | H |
| D-072 | Realm topology | Realm per window, shared module cache | ★★★★ | M |
| D-073 | TS at runtime | No — build-time strip only | ★★★ | H |
| D-074 | Module loader | Custom synchronous bytecode loader, ESM semantics | ★★★ | H |
| D-075 | Async glue | Engine event loop hooked into Tokio reactor | ★★★ | M |
| D-076 | GC tuning | Generational off (QuickJS), incremental on long-lived | ★★ | M |
| D-077 | Stack size | 1 MiB JS stack, configurable | ★ | H |
| D-080 | DSL transform | Babel plugin v1, SWC plugin v2 | ★★★ | H |
| D-081 | Bundler | esbuild for app, Cargo for host | ★★★ | H |
| D-082 | Dev server | Custom (`carbon dev`) on top of esbuild | ★★ | H |
| D-083 | HMR design | Reactivity-aware, signal-graph-preserving | ★★★ | M |
| D-084 | Source map strategy | High-resolution, end-to-end through FFI | ★★★ | M |
| D-085 | TS type checking | tsc daemon, gated by config | ★★ | H |
| D-086 | Package manager | pnpm, with workspace pinning | ★ | H |
| D-090 | Plugin loading | C ABI dylib (Rust/Zig), v2 adds WASM | ★★★★★ | H |
| D-091 | Manifest format | TOML | ★★ | H |
| D-092 | Hot reload | Persisted state via `Persist` trait | ★★★ | M |
| D-093 | Plugin language matrix | Rust first-class, Zig first-class, C++ via shim | ★★★ | M |
| D-094 | Plugin event model | Async events, correlation IDs for replies | ★★★ | H |
| D-095 | Inter-plugin RPC | Through host; no direct shared memory v1 | ★★★ | H |
| D-096 | Plugin dev tooling | `carbon plugin create/dev/test` CLI | ★★ | H |
| D-100 | IPC transport | Shared memory ring buffer, named-pipe fallback | ★★★★ | M |
| D-101 | Codec | MessagePack v1, postcard for typed paths v2 | ★★★ | H |
| D-102 | Framing | Length-prefixed (varint), single message | ★★★ | H |
| D-103 | Linux IO primitive | io_uring when present, epoll fallback | ★★★ | M |
| D-104 | Windows IPC | Named pipes via `tokio::net::windows::named_pipe` | ★★★ | H |
| D-105 | macOS IPC | Mach ports for low-latency, Unix socket fallback | ★★★ | M |
| D-106 | Capability tokens vs string ops | Numeric tokens, registered at boot | ★★★ | H |
| D-107 | Backpressure | Bounded queue, shed-oldest with telemetry | ★★ | M |
| D-110 | Permission model | Capability-based, manifest-static + runtime grant | ★★★★★ | H |
| D-111 | Granularity | Fine-grained per-API; named groups for UX | ★★★★ | H |
| D-112 | OS sandbox | seccomp+landlock (Linux), AppContainer (Win), sandbox-exec (mac) | ★★★★ | M |
| D-113 | Policy compilation | Build-time from `@needs`, attested at boot | ★★★★ | M |
| D-114 | Delegation | Capability-passing, scoped to call tree | ★★ | M |
| D-115 | Audit log | Append-only, per-app, hashed | ★★ | M |
| D-120 | Storage primitive | SQLite for relational, Redb for KV | ★★★ | H |
| D-121 | Schema migrations | Versioned, plugin-owned | ★★ | H |
| D-122 | Concurrency mode | WAL, single writer, many reader | ★★★ | H |
| D-123 | Encryption | OS-keychain-wrapped key, optional SQLCipher | ★★ | M |
| D-124 | Sync vs async access | Async wrapper, `spawn_blocking` underneath | ★★ | H |
| D-130 | TLS stack | rustls | ★★★★ | H |
| D-131 | HTTP client | hyper + reqwest | ★★★ | H |
| D-132 | HTTP/3 default | Off v1, on v2 with feature flag | ★★ | M |
| D-133 | DNS resolver | hickory-dns (async, DoH-capable) | ★★ | M |
| D-134 | Certificate roots | webpki-roots embedded, OS roots opt-in | ★★ | M |
| D-135 | Connection pooling | hyper default, configurable per-host | ★ | H |
| D-140 | Update protocol | TUF | ★★★★ | M |
| D-141 | Delta strategy | bsdiff/zstd patches | ★★★ | M |
| D-142 | Signing | Ed25519 + Sigstore optional | ★★★ | H |
| D-143 | Install timing | Background download, prompt on next launch | ★★ | H |
| D-144 | Rollback | A/B partition with refcount | ★★★ | M |
| D-150 | Observability format | OpenTelemetry (OTLP) | ★★★ | M |
| D-151 | Tracing crate | `tracing` + `tracing-subscriber` | ★★★★ | H |
| D-152 | Devtools wire | Custom JSON-RPC; CDP-compat shim later | ★★★ | M |
| D-153 | Metrics | Prometheus text, push exporter | ★★ | M |
| D-154 | Crash reporting | Crashpad (Breakpad successor) | ★★★ | H |
| D-160 | Error type | `thiserror`-derived enum per crate; `anyhow` only at edges | ★★★★ | H |
| D-161 | Panic vs error | Errors for IO/users; panics for bugs | ★★★ | H |
| D-162 | FFI error envelope | Stable code + UTF-8 message, no panic | ★★★ | H |
| D-163 | Recoverability classes | `Fatal/Restartable/Recoverable` enum surfaced | ★★ | M |
| D-170 | Asset bundling | Build-time, content-addressed | ★★★ | H |
| D-171 | Asset addressing | BLAKE3 hash | ★★ | H |
| D-172 | Lazy load | First reference triggers, with predictive prefetch | ★★ | M |
| D-173 | Image format pipeline | Decode-on-load, cache decoded textures | ★★ | M |
| D-180 | Cross-platform delta | Conditional compilation + traits | ★★★ | H |
| D-181 | macOS native dialogs | Cocoa via `objc2` | ★★ | H |
| D-182 | Windows surface | Win32 + DXGI; WinUI3 only opt-in | ★★ | H |
| D-183 | Linux surface | wayland-client direct, X11 via xcb fallback | ★★ | M |
| D-184 | Packaging | OS-native (msi, dmg, AppImage/flatpak) | ★★ | H |
| D-190 | Render snapshot tests | Pixel-diff with tolerance + golden bank | ★★★ | H |
| D-191 | GPU CI | CPU rasterizer (Skia CPU backend) for determinism | ★★★ | M |
| D-192 | Plugin test harness | In-process mock host (`carbon-plugin-test`) | ★★★ | H |
| D-193 | Property tests | `proptest` for IPC codecs and scheduler | ★★ | H |
| D-194 | E2E | A small `playwright`-style for the runtime | ★★ | M |

---

## Lock-first list

These are the 10 decisions whose reversal would force re-platforming, in priority order:

1. **D-001 Host language: Rust.** Everything below presumes a memory-safe systems language with a stable ABI story.
2. **D-070 JS engine: rQuickJS.** Embedded JS choice is sticky; bytecode format and realm semantics propagate to the build pipeline.
3. **D-040 Renderer: Skia.** Mobile/web reach, text shaping, and color management all flow from this.
4. **D-051 Reactivity: fine-grained signals.** Forecloses VDOM diffing; the framework, scheduler, and HMR design all assume it.
5. **D-090 Plugin loading: C-ABI dylib + WASM tier later.** Defines the trust boundary; switching is a major version event.
6. **D-110 Capability-based permissions, derived at build.** The differentiator vs Electron/Tauri-1; downstream of `@needs` semantics.
7. **D-005 FFI surface: versioned v-table.** Wrong ABI shape locks the project into source-incompatible breaking changes forever.
8. **D-100 IPC transport: shared memory ring buffer.** Per-call latency budget for 144 fps UIs lives or dies here.
9. **D-015/D-016 Process and window model.** Inverting "single host, multi-window" later requires re-doing IPC, plugin lifecycle, and crash isolation.
10. **D-031 Allocator: mimalloc.** Sneaky 5–15% wins per release; codifying it now avoids paying the migration tax later.

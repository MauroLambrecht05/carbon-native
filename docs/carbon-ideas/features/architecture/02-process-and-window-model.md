# 02 — Process and Window Model

The shape of "what is a process, what is a window, what runs where" is the most consequential choice after language. It determines crash isolation, GPU resource sharing, IPC volume, and the size of a fresh window in seconds and megabytes.

---

## D-015 — Process model

**Decision.** Single host process, multi-process site-isolation, or hybrid?

**Options.**

- **Single process, multi-thread** (Tauri 1.x default; SwiftUI; Compose Desktop).
- **Multi-process, site-isolated** (Chromium; Electron; modern web).
- **Hybrid**: single host + opt-in subprocess for untrusted content.

**Tradeoff matrix.**

| Option | Memory | Cold start | Crash isolation | IPC overhead | Code complexity |
|---|---|---|---|---|---|
| Single | ++ | ++ | −− | n/a | + |
| Multi-process | −− | − | ++ | −− | −− |
| Hybrid | + | + | + | − | − |

**Deep dive.**

Chromium's site-isolation exists because the *threat model is the open web*: any page can include an untrusted iframe, exploits chain through V8, and you need to keep `evil.com` from reading `bank.com`'s memory in the same process. Carbon's threat model is different. The TS code is your code. Plugins are loaded from a manifest you signed. The "open web" attack surface is not present.

What you pay for site-isolation is staggering. Chromium's renderer process is roughly 80–150 MB resident before it does anything. Each new `BrowserContext` adds a similar amount. Per-call IPC across processes is on the order of 10–50 µs even with the most carefully tuned shared-memory MOJO transport. Carbon's whole bet is that *one Skia context, one JS engine, one scene graph, all in one address space* gives you sub-1 µs prop updates and sub-100 ms cold start. You cannot reach those numbers across a process boundary.

The right shape is **single-process by default, sub-process only for explicitly untrusted content**. v2's WASM plugin tier may run in-process inside a wasmtime instance (which gives you per-instance memory isolation without a syscall hop). True process splits stay reserved for: (a) GPU process when the GPU driver is unstable on a given platform, (b) sandboxed plugins for users who explicitly opted into "run this untrusted plugin", (c) crash-rate-elevated plugins under watchdog supervision.

**Verdict.** **Single process, multi-thread; subprocess gated by explicit opt-in.** Flips if Carbon ever hosts user-supplied JS-as-content (a la a notebook or app marketplace where untrusted .tsx runs).

**Confidence.** Medium. **Rank.** ★★★★★

---

## D-016 — Window model

**Decision.** How are windows realized in process and thread space?

**Options.**

- **One process per window** (Chromium-ish).
- **One thread per window, shared process** (native Win32 / AppKit pattern).
- **Single UI thread driving N windows** (some game engines; SDL apps).

**Tradeoff matrix.**

| Option | Memory per window | Independence | Surface management | Multi-monitor smoothness |
|---|---|---|---|---|
| Process | −− | ++ | + (per-process GPU device) | + |
| Thread/window | + | + | + | ++ |
| Single UI thread | ++ | − | ++ | + |

**Deep dive.**

A modern OS exposes one window-server "surface" per top-level window. macOS hands you a `CAMetalLayer` per `NSWindow`; Windows gives you a `IDXGISwapChain` per `HWND`; Wayland a `wl_surface`. The GPU driver does not require a dedicated thread per surface — but the *event loop* underneath each surface absolutely benefits from one. macOS's main thread is special (it owns the run loop and AppKit), while secondary windows can run on dispatch queues but with restrictions. Windows lets any thread own an HWND, but that thread must pump that HWND's message queue; if it blocks, that window freezes.

The sweet spot for Carbon: **one host process, one render thread, one UI/scheduler thread per window**. Each window's UI thread runs the reactivity scheduler, computes the dirty regions, and produces a *frame plan* (list of Skia op-list pointers and their transforms). The render thread (one per process, or one per GPU adapter on multi-GPU systems) consumes frame plans from all windows, encodes GPU command buffers, and submits. This avoids the AppKit "main thread only" trap by keeping the per-window event loop owned by AppKit on macOS while the Carbon scheduler runs in parallel and posts results back via `dispatch_async` to the main thread.

On Windows, each window's HWND should be created on a dedicated thread to keep `WM_PAINT` responsive even when another window is busy. On Wayland, all `wl_surface` events arrive on the connection thread; multi-window dispatch happens via `wl_display_dispatch_queue` on a per-window `wl_event_queue`.

**Verdict.** **One UI thread per window, shared render thread, shared host process.** Flips only on macOS where the AppKit main-thread requirement may force the first window to live on the main thread.

**Confidence.** Medium. **Rank.** ★★★★★

---

## D-017 — GPU process isolation

**Decision.** Does the GPU live in the host process or a separate one?

**Options.**

- **Inline (same process).**
- **Separate GPU process** (Chromium model).

**Tradeoff matrix.**

| Option | Memory | Driver-crash recovery | IPC overhead per frame | Multi-window cost |
|---|---|---|---|---|
| Inline | ++ | − | none | ++ |
| Separate | − | ++ | + (mappable buffers + handle) | + |

**Deep dive.**

A GPU process exists because GPU drivers crash. The Linux Nouveau driver, the Intel UHD 620 on certain kernel versions, the AMD `amdgpu` reset path, the Windows `TDR` (Timeout Detection and Recovery) — all of these can hang or kill any process holding a GPU context. If the GPU lives in the host process, a driver hang takes the whole app with it. If it lives in a separate process, the host can detect the hang, kill and restart the GPU process, and re-create surfaces — the user sees a flash, not a crash report.

For v1, with a small user base and tight budget, an inline GPU is the right call: less memory, simpler, no shared-buffer marshaling. The mitigation is to wrap the GPU device in a watchdog: if `glFinish` or `vkQueueSubmit` does not return within a timeout, we mark the device dead, tear down the swapchains, and recreate. This is what some game engines do.

For v2, especially as Carbon is used by enterprises that ship to laptops with a long tail of GPU drivers, splitting the GPU into a dedicated process becomes worth the per-frame IPC cost (which can be kept under 100 µs with a shared-memory ring of command buffers — Chromium proves this).

**Verdict.** **Inline GPU in v1, plan for split in v2.** Flips earlier if telemetry shows GPU-driver crashes are a top-10 instability source.

**Confidence.** Medium. **Rank.** ★★★★

---

## D-018 — Plugin process model

**Decision.** Where does a native plugin run?

**Options.**

- **In-process dylib** (current SDK; loaded via `dlopen`).
- **Out-of-process subprocess** (one process per plugin, IPC over pipe).
- **WASM in-process** (sandboxed in the same process via wasmtime).
- **VM-isolated** (Firecracker microVM, gVisor) — production-impractical.

**Tradeoff matrix.**

| Option | Per-call latency | Crash isolation | OS-API access | Sandbox | Hot reload |
|---|---|---|---|---|---|
| Dylib | ++ | −− | ++ (full) | − (process-level only) | feasible |
| Subprocess | − | ++ | ++ | + (seccomp etc.) | feasible |
| WASM | + | ++ | − (whitelisted only) | ++ | trivial |
| MicroVM | −− | ++ | depends | ++ | infeasible |

**Deep dive.**

A native dylib call is ~5 ns (the indirect call through PLT). A subprocess RPC is at minimum ~5 µs (write to socket, kernel context switch, read on other side, dispatch, reply). That is a 1000× difference. For a plugin called once per second (filesystem watcher), the difference is invisible. For a plugin called per-frame (CPU graph polling sysinfo), subprocess is unviable.

The only plugins that *cannot* run in-process safely are those that handle untrusted input that might trigger memory-corruption bugs in the plugin itself (image decoders, font parsers, anything touching network protocols). For those, a subprocess + seccomp is correct. Carbon's plugin SDK currently assumes in-process; v2's WASM tier is the right answer for sandboxing without process splits.

The practical model is tiered:

1. **First-party / vendored plugins**: in-process Rust/Zig dylib.
2. **Third-party trusted (signed manifest, audited code)**: in-process by default, opt-in subprocess.
3. **Third-party untrusted (one-click install)**: WASM in-process via wasmtime, capability-restricted.
4. **High-risk parsers**: subprocess with seccomp/AppContainer.

**Verdict.** **Dylib v1; tiered model in v2 with WASM as the untrusted default.** Flips never for first-party.

**Confidence.** High. **Rank.** ★★★★★

---

## D-019 — Window-to-thread mapping

**Decision.** How are UI threads allocated relative to windows?

**Options.**

- **One UI thread per window**, threads pinned, separate scheduler instances.
- **Single UI thread**, multiplexed scheduler.
- **Cooperative pool**, work stolen across windows.

**Tradeoff matrix.**

| Option | Throughput | Per-window latency | Memory | OS-API compatibility |
|---|---|---|---|---|
| Per-window | ++ | ++ | − | + (some platforms restrict) |
| Single | + | − (head-of-line blocking) | ++ | ++ |
| Pool | + | + | + | − (thread-API conflicts) |

**Deep dive.**

The argument for one UI thread per window is that platform UI APIs are not free-threaded. AppKit pins UI work to the main thread; Wayland surface events arrive on the connection thread; Windows requires that whoever creates the HWND pumps its messages. With one UI thread per window, you align the OS's threading model to your scheduler's, and a hung scheduler in window A does not block window B. The cost is N schedulers (each with its own task queue, frame timer, signal subscribers) and the synchronization for cross-window state.

The cross-window state problem is solved by separating *reactive state* (signals, stores, derived computations) from *UI state* (which scheduler owns which subtree). A signal lives in a shared atomic-refcounted cell; subscribers are per-scheduler. A write to the signal walks the subscriber list and posts a wake-up to each scheduler's queue. The wake-up is cheap (bounded MPSC queue + condvar/eventfd).

**Verdict.** **One UI thread per window, shared signal bus.** Flips on memory-constrained platforms (mobile) where one thread total is forced.

**Confidence.** Medium. **Rank.** ★★★★

---

## D-020 — Crash isolation strategy

**Decision.** When a plugin or component crashes, what does the user see?

**Options.**

- **Watchdog supervisor restart** (separate watcher process).
- **In-process panic catcher** (`catch_unwind`) plus restart of subsystems.
- **OS crash handler only** (Crashpad writes minidump, app dies).

**Tradeoff matrix.**

| Option | UX continuity | Code complexity | Reporting fidelity |
|---|---|---|---|
| Watchdog | ++ | + | + |
| `catch_unwind` | + | − (must isolate state) | + |
| OS handler only | −− | ++ | ++ |

**Deep dive.**

A watchdog process is ~2 MB resident, runs no UI, and exists solely to relaunch the host on crash. It also doubles as the crash-report uploader (the host is dead at crash time and cannot send the report itself). Crashpad's `crashpad_handler` does this on Chromium; Sentry's native SDK uses Crashpad under the hood.

In-process `catch_unwind` is brittle because Rust's `panic=abort` (which we recommend) does not unwind, so there is nothing to catch. With `panic=unwind` you can isolate per-plugin handlers, but the cost in binary size and the foot-gun across FFI boundaries makes it a worse choice. The watchdog gives you everything `catch_unwind` would give you and more, at the cost of one extra process.

**Verdict.** **Watchdog supervisor + Crashpad handler. `panic=abort` host.** Flips never.

**Confidence.** Medium. **Rank.** ★★★

---

## D-021 — Subprocess for untrusted plugins

**Decision.** Mechanism for sandboxing plugins that the user opts in to running.

**Options.**

- **Subprocess with seccomp/AppContainer/sandbox-exec.**
- **WASM (wasmtime) in-process.**
- **Both — choose per plugin.**

**Tradeoff matrix.**

| Option | Performance | Sandbox strength | Native-API access | Ease of authoring |
|---|---|---|---|---|
| Subprocess | − | + | full (with sandbox holes) | + (write normal code) |
| WASM | + | ++ | restricted | + |
| Both | n/a | best | n/a | − (two paths) |

**Deep dive.**

A subprocess sandbox via seccomp-bpf restricts which syscalls the plugin can make. The kernel filter is set with `SECCOMP_SET_MODE_FILTER` and the plugin process inherits it; any disallowed syscall returns `EPERM` or kills the process. This is what Chromium's renderer uses. The set of allowed syscalls is hard to get right — modern glibc uses `clone3`, `rseq`, `getrandom`, all of which need explicit allowance — and a too-tight policy crashes the plugin in confusing ways. Landlock (Linux 5.13+) provides path-based file restrictions atop seccomp, which is the missing piece for filesystem capability scoping.

WASM in-process has the advantage that the sandbox is *in the bytecode itself* — there is no syscall to filter, only the imports the host provides. The cost is that "open a file" becomes "call a host import that opens a file with this capability token", which the plugin author writes against `wasi-filesystem` or a Carbon-specific WASI extension. The ergonomic issue is that not all native crates compile to wasm32 (anything with inline asm, or with platform-specific syscalls).

**Verdict.** **Both, tiered: WASM is the default for marketplace plugins; subprocess+seccomp/AppContainer for plugins that need full native APIs but cannot be trusted.** v2 work.

**Confidence.** Medium. **Rank.** ★★★

---

## D-022 — Headless / server windows

**Decision.** Does Carbon support a "window" with no visible surface?

**Options.**

- **Yes — `OffscreenWindow` first-class.**
- **No — windows always have a surface.**

**Tradeoff matrix.**

| Option | Use cases enabled | Code complexity | Test infrastructure |
|---|---|---|---|
| Yes | snapshot tests, server rendering, image export, AI-driven UI | + | ++ |
| No | simpler | n/a | − |

**Deep dive.**

A first-class offscreen window is the same code path as a real window, with the surface backed by a Skia GPU texture or a CPU `SkBitmap` rather than an OS swapchain. The benefit is large: the test harness uses the same scheduler, layout, paint pipeline, with `assert_pixels(actual, golden)` running in CI without a display server. It also enables "render this view to PNG" features and ties cleanly into accessibility tree extraction.

The cost is small if designed in early: the Skia surface abstraction (`SkSurface`) already supports both raster and GPU backends, and Carbon's own surface trait can present-into-OS or present-into-buffer without scheduler changes.

**Verdict.** **First-class `OffscreenWindow`.** Flips never if testing matters.

**Confidence.** Medium. **Rank.** ★★

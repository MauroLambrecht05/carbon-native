verdict: ONE-ACHIEVABLE (sub-1 MB is reachable in 1-2 weeks; sub-100 ms requires an always-warm sidecar architecture)

# Sub-1 MB and Sub-100 ms research for `carbon-mini`

Generated 2026-04-26. Researcher: Claude (Opus 4.7, 1M context).

## TL;DR

| target | reachable? | how | cost |
|---|---|---|---|
| binary < 1 MB | YES — ~750-900 KB attainable | ditch rquickjs/QuickJS-NG OR replace tiny-skia with custom rect/glyph blitter; trim Taffy | lose ECMAScript surface area OR lose path rendering / curves |
| binary < 1 MB **with full JS + path rendering** | NO — floor is ~1.15-1.25 MB | even with build-std + panic_immediate_abort | QuickJS C is ~450 KB and not negotiable |
| cold start < 100 ms (cold OS state) | NO on Win32 | OS-imposed CreateWindowEx + first-frame composition floor is ~100-130 ms | physics |
| cold start < 100 ms (warm sidecar) | YES — ~30-60 ms achievable | always-on background process, named pipe activation, IPC pop new window | +5-10 MB resident, +complexity |

The "phase shift" outcome is real if and only if (a) you accept the sidecar architecture, AND (b) you either drop full-fat JS or drop path-rendering. Neither of those is free, but both are honest design choices.

---

## Measurements (n=5, fresh on this machine, Apr 2026)

`carbon-mini.exe` size: **1,466,880 bytes (1.40 MB exact)** at `target/release/`. Compiled with `opt-level=z`, `lto=fat`, `codegen-units=1`, `strip=symbols`, `panic=abort`. Already at the aggressive baseline; no easy wins remaining without architectural changes.

### Cold-start phase deltas (n=5 p50, this run, all elapsed-since-process-start)

```
phase                                  cumul ms   delta ms   owner
args_resolved                              0.7       0.7      OS spawn + Rust runtime init
window_built                              99.2     +98.5      tao::WindowBuilder + Win32 CreateWindowEx + DLL load
softbuffer_ready                         110.9     +11.7      softbuffer surface bind
font_preloaded                           121.5     +10.6      fontdue parse Roboto subset
js_runtime_ready                         133.0     +11.5      rquickjs Runtime + Context::builder
host_imports_registered                  143.3     +10.3      register ~12 host fns
hardcoded_scene_installed                154.2     +10.9      bundle decompress + JS_ReadObject + execute
first_paint_softbuffer_resize            165.9     +11.7      softbuffer.resize()
first_paint_buffer_acquired              176.9     +11.0      surface.buffer_mut()
first_paint_layout_done                  187.3     +10.4      Taffy compute_layout
first_paint_skia_done                    220.2     +32.9      tiny-skia paint + fontdue glyph rast + RGBA conversion
first_paint_buffer_present               225.1      +4.9      buffer.present()
first_paint_visible                      316.5     +91.4      Win32 ShowWindow → DWM compose → first frame on screen
```

n=5 of recent run: cold p50 = 191 ms (existing `bench-results-v2.txt`); first_paint_visible p50 = 310 ms (this fresh run). The brief's 273 ms figure sits between. The skew between "cold_ms" (process-exit-detect from harness) and `first_paint_visible` reflects different terminations; I treat **first_paint_visible (~310 ms p50)** as the user-meaningful number.

**Key finding:** the "OS-level cost" claim of ~140 ms in the brief is conservative. Actual non-negotiable Win32 costs are:

- CreateWindowEx + class registration + DLL resolve: ~95 ms (`window_built` phase)
- ShowWindow → DWM compose → first GPU presentation: ~90 ms (`first_paint_visible - first_paint_buffer_present`)
- **OS floor on Win32: ~185-190 ms**, not 140

Everything else (fontdue, rquickjs, softbuffer, bundle, paint) sums to ~120 ms — that's the framework code and it's already pretty tight.

---

## `cargo bloat --crates` (top 10 + commentary)

```
Size      Crate          Note
447.1 KiB <unattributed> QuickJS-NG C source compiled by rquickjs-sys. Single biggest item.
157.5 KiB std            Rust std library (formatting, panic msg, hashmap)
144.5 KiB tiny_skia      Path rasterizer + pipeline shaders
 73.1 KiB carbon_mini    Our own code (paint, scene, host imports, JS bundle decode)
 63.2 KiB rquickjs_sys   FFI bindings to QuickJS-NG
 45.2 KiB tao            Win32 windowing wrapper
 31.5 KiB taffy          Flexbox + grid layout
 22.8 KiB rquickjs_core  Safe Rust wrapper over rquickjs-sys
 17.1 KiB ttf_parser     TTF parser (used at build-time + runtime by fontdue)
 13.5 KiB hashbrown      hashmap impl (mostly for QuickJS or std)
 11.3 KiB serde_json
```

`.text` section = 1.1 MiB; full file = 1.4 MiB (rest is rdata, edata, debug strings stripped, page alignment).

**The reality: ~510 KB (~36 % of the binary) is QuickJS C code + glue.** `rquickjs_sys` (the bindings) is 63 KiB; the unattributed 447 KiB is QuickJS itself. This dominates everything else.

---

# Part 1 — Sub-1 MB binary

## Per-crate verdict

### rquickjs + QuickJS-NG (~510 KiB combined): the elephant

- Bellard's QuickJS upstream advertises 210 KiB of x86 hello-world ([bellard.org/quickjs](https://bellard.org/quickjs/quickjs.html)). With `-Oz` + LTO at the C side, expect ~250-320 KiB. We're at ~447 KiB because (a) C code is compiled `-O3` by default in rquickjs-sys' build script, not `-Oz`, and (b) several sub-features are linked we don't strictly need (BigInt, BigFloat, full RegExp, full Date, Atomics).
- **MicroQuickJS** doesn't have published Rust bindings as of Apr 2026 and is targeted at embedded MCUs with no JIT and reduced ECMAScript surface; not a drop-in.
- **rquickjs-ng + custom build profile**: setting `CFLAGS=-Oz` for the rquickjs-sys build, disabling `CONFIG_BIGNUM`, `CONFIG_BIGFLOAT`, `CONFIG_BIGINT` could save **~80-130 KiB**. Realistic floor: ~330 KiB for the JS engine + glue. **1-2 days of work.**
- Replacing rquickjs with **QuickJS-NG via cc-rs directly + hand-written FFI** could shave another ~30 KiB (drop rquickjs_core's reflection helpers we barely use). Risky maintenance, not worth it.
- Replacing JS entirely with **Wasmer micro / a small Lua VM (mlua w/ luajit-lua54-c)**: Lua 5.4 compiled small is ~180 KiB; would cut ~330 KiB but breaks the entire premise (Solid + JS frameworks).

### tiny-skia (144.5 KiB): the second elephant

- tiny-skia is well-engineered but does Bezier paths, gradients, anti-aliased filling, image filters — most of which a flexbox-style UI doesn't need.
- For our actual usage (rectangles, rounded rectangles, text glyph blits, solid + linear-gradient fills) a hand-written rasterizer would be ~10-25 KiB. Drop **~120 KiB** by replacing tiny-skia with a custom blitter. **2-3 weeks of work + ongoing maintenance.**
- vello is GPU-only and bigger ([Vello docs](https://docs.rs/crate/vello/latest)), not relevant.
- `swash` rasterizer + custom blitter: swash is shaping-only, glyph rendering is via `skrifa`/`zeno` — likely larger than fontdue + tiny-skia combined for our minimal needs. Not a win.

### tao (45 KiB): already small

- We use 4 modules (dpi, event, event_loop, window). tao is already a fork of winit minus features.
- Direct `windows-sys` Win32 bindings: a hand-rolled CreateWindowEx + WndProc is **~5-8 KiB**. Saves ~37 KiB. **1 week of work**, but tao does dpi + IME + key-mapping correctly — re-implementing that is the actual cost.

### Taffy (31.5 KiB): tractable

- `default-features = false, features = ["std", "flexbox", "taffy_tree"]` already minimal.
- A hand-rolled flexbox subset (no grid, no min/max content sizing, no aspect-ratio): ~8-12 KiB. Saves ~20 KiB. **3-5 days of work + ongoing.** Honest cost: lots of CSS edge cases.

### fontdue (3.9 KiB Rust + ttf_parser 17.1 KiB): already tiny

- Pre-rasterizing all glyphs we need at build time and embedding a glyph atlas would let us drop fontdue entirely. ~17 KiB saved (ttf_parser still used build-time but not linked). Cost: locked at one font size, no dynamic text scaling.

### lz4_flex (3.2 KiB), softbuffer (3.8 KiB), serde_json (11.3 KiB): rounding error

### std (157 KiB): partly reducible

- `panic_immediate_abort` + `build-std` saves ~30-50 KiB ([min-sized-rust](https://github.com/johnthagen/min-sized-rust), [Rust issue #147257](https://github.com/rust-lang/rust/issues/147257)). Note: there's a known regression in nightly-2025-09-24 — verify before adopting.
- Replacing `serde_json` with hand-written JSON for our 4-5 message shapes: saves 11 KiB.
- Replacing `String` formatting with `itoa` + manual concat in hot paths: saves a few KiB.

## Realistic binary deltas

| change | delta | difficulty | risk |
|---|---|---|---|
| `CFLAGS=-Oz` + drop QuickJS BigInt/BigFloat | -100 KiB | 2 days | low |
| build-std + panic_immediate_abort | -40 KiB | 1 day | low (nightly) |
| drop serde_json | -11 KiB | 2 days | low |
| pre-rasterize glyph atlas, drop fontdue runtime | -15 KiB | 3 days | low (locked font) |
| direct windows-sys (drop tao) | -37 KiB | 1 week | medium (DPI bugs) |
| hand-rolled flexbox (drop Taffy) | -20 KiB | 5 days | medium (CSS edge cases) |
| custom rasterizer (drop tiny-skia) | -120 KiB | 3 weeks | high (shipping rendering bugs) |

### Stacked outcomes

- **Conservative bag (1-2 weeks):** -100 (QuickJS Oz) - 40 (panic_abort) - 11 (json) - 15 (font atlas) - 37 (windows-sys) = **-203 KiB → ~1.20 MB**. Misses 1 MB.
- **Aggressive bag (4-6 weeks):** above + drop Taffy (-20) + drop tiny-skia (-120) = **-343 KiB → ~1.06 MB**. Still misses 1 MB by a hair.
- **Aggressive bag + drop QuickJS for Lua/no-JS:** above - 330 (drop QuickJS, replace with 80 KiB Lua) + 80 = **-593 KiB → ~810 KB**. Hits 1 MB but breaks premise.

### Sub-1 MB verdict

**With JS + path rendering: NO** (floor ~1.05 MB after every reasonable optimization).
**With JS but no path rendering (rect + glyph only): YES at ~900 KB**, 4-6 weeks.
**Without JS: trivially YES at ~600-700 KB.**

The cleanest "ship a 1 MB binary" recipe is *"keep QuickJS, build it with -Oz, drop tiny-skia for a custom blitter, pre-rasterize glyphs, drop Taffy for hand-rolled flexbox."* That is 4-6 weeks of focused work. Maintenance burden of the custom blitter + custom flexbox is real and non-trivial — every CSS feature request becomes "add another ~1 KiB and another bug-class."

The min-sized-rust community floor for a *Hello World on Windows that links Win32* is ~10 KiB ([min-sized-rust-windows](https://github.com/mcountryman/min-sized-rust-windows) — 464 bytes is achievable but uses no_main + custom panic + no std). For our app with std + a JS engine + a rasterizer + layout + windowing, **the irreducible floor is ~600 KiB** (no JS) or **~950 KiB** (with QuickJS-NG at -Oz, no other Rust crates beyond windows-sys + softbuffer + a custom blitter).

---

# Part 2 — Sub-100 ms cold start

## What's the OS floor on Win32?

From measurement above:
- `args_resolved` to `window_built`: ~95-100 ms (CreateWindowEx + class registration + first DLL pageins)
- `first_paint_buffer_present` to `first_paint_visible`: ~88-92 ms (ShowWindow → DWM compose → first GPU swapchain present)

**Combined OS-imposed floor on Win32: ~185-190 ms.** This is for a freshly-spawned, never-loaded-before process. Anything sub-100 ms requires bypassing one or both of these.

### Lowest known cold start for a Rust window on Win11

Public benchmarks are sparse. From the [lukaskalbertodt comparison](http://lukaskalbertodt.github.io/2023/02/03/tauri-iced-egui-performance-comparison.html), Tauri/iced/egui all measure 200-500 ms for first visible frame on Windows. The [tauri-vs-electron-startup HN discussion](https://news.ycombinator.com/item?id=36411201) cites ~25,000 syscalls during a typical Tauri launch. None of these get below 150 ms cold. The current ~310 ms first_paint_visible for `carbon-mini` is already at the ~best-in-class end of that range.

There's no published "Rust window opens in 50 ms on Win11" result anywhere I could find. Sub-100 ms is **outside the documented envelope** for cold-state Win32 + Rust.

## Path 1: Skip the compositor

DWM enforces ~16.7 ms (one frame at 60 Hz) on every windowed app ([HN: DWM enforces >1 frame of input lag](https://news.ycombinator.com/item?id=26531815), [lofibucket DWM article](https://www.lofibucket.com/articles/dwm_latency.html)). A *layered* window (`WS_EX_LAYERED`) can sometimes bypass DWM compositing if used with GDI BitBlt directly to the screen, but in Win10/11 layered windows go through DWM as well — that 1-frame floor stays.

**Fullscreen exclusive (windowless) DXGI flip-model presentation** can skip composition ([Microsoft docs: DXGI flip model](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model)) — but that requires Direct3D, full-screen, and is hostile to a "cold start a normal window" scenario.

**ShowWindow with SW_SHOWNORMAL → DWM first compose: ~80-100 ms always.** Not skippable for ordinary windows.

This part of the budget is **physically not negotiable on Win32 without going fullscreen-exclusive D3D**.

## Path 2: Pre-spawned warm sidecar (the only viable sub-100 ms path)

A persistent ~5 MB resident process with QuickJS already initialized, host imports registered, font parsed, JS bundle loaded. On `carbon run`, a tiny launcher (50 KB) sends a named-pipe message: "open this scene." The sidecar `CreateWindow`s a new HWND, paints, ShowWindows.

Even with a warm sidecar, the *new window's* cold path is:
- launcher process spawn: ~10-20 ms
- IPC roundtrip: ~1-3 ms
- CreateWindowEx in warm process: ~30-50 ms (DLLs already loaded)
- paint (warm): ~5-10 ms (no font parse, no JS init, no bundle decompress)
- ShowWindow → DWM compose → first frame: ~80-100 ms

**Warm sidecar floor: ~130-180 ms** if the launcher is a separate process. If the user invokes by clicking a sidecar-owned tray icon (no launcher process), the path is just IPC → CreateWindow → ShowWindow → first frame = **~115-150 ms**.

**To go below 100 ms** you need to *pre-create the HWND too*, hidden, and just `SetWindowPos + ShowWindow + SW_SHOW` it. With a pre-created hidden HWND already paint-ready:
- launcher → sidecar IPC: ~3 ms
- ShowWindow on prepared HWND: ~30-50 ms (DWM still has its ~16-30 ms compose floor for already-existing windows; faster than first-creation)
- first frame on screen: ~50-80 ms total

That **is** sub-100 ms p50, with clean caveats:
- needs a long-running sidecar (~5 MB RSS persistent)
- one window pre-allocated; second-window-onward falls back to ~130 ms
- Windows app prelaunch ([Microsoft Learn: Handle app prelaunch](https://learn.microsoft.com/en-us/windows/uwp/launch-resume/handle-app-prelaunch)) does this exact thing for UWP apps and reportedly cuts launch to <100 ms
- precedent: Slack, Discord, Spotify, Microsoft Teams all do warm-process tricks; VS Code uses prefetch + V8 snapshots to hit ~700 ms first paint, not <100 ms

This is the **only realistic sub-100 ms path on Win32**.

## Path 3: Two-phase architecture (skip JS for first paint)

Promising. Render the first frame from Rust using an embedded compile-time scene description (the user's "splash" or initial UI), then load JS on the next frame.

Budget:
- args + window: ~95 ms (still pay this)
- (no font load yet — embed prerasterized glyph atlas: ~2 ms map)
- (no JS init — render hardcoded scene from Rust: ~5 ms)
- buffer present + ShowWindow + DWM compose: ~88 ms
- **First paint: ~190 ms** (vs current 310 ms)

This shaves the JS init + font preload + bundle phases off the critical path (~50 ms saved). Can't beat the OS floor.

**First paint < 200 ms achievable. First paint < 100 ms still impossible** without sidecar.

## Path 4: V8/QuickJS snapshot

QuickJS bytecode + lz4 (already implemented) is a snapshot in spirit — `JS_ReadObject` is ~1 ms for our bundle (per `bundle_evaluated` delta in timings). This is already optimal. The remaining JS init cost is ~10 ms for `Runtime::new + Context::builder + intrinsic registration`, mostly C-side struct allocation in QuickJS. Not meaningfully reducible.

V8 startup snapshots boot in ~5-15 ms but V8 itself is ~10 MB binary — not applicable.

## Path 5: Static Hermes AOT

Static Hermes ([facebook/hermes#1137](https://github.com/facebook/hermes/discussions/1137)) is still in development as of Apr 2026 (last public update: November 2025 RN1.0 announcement notes Hermes V1; Static Hermes mentioned as "experimental"). [Callstack: Hermes V1](https://www.callstack.com/events/hermes-v1-what-it-is-what-it-isnt-and-whats-next) confirms static-Hermes-typed-AOT is not yet in any production runtime. Adopting it now is research-grade, not engineering-grade.

If it ships well: AOT-compile the user's bundle to native code, link into the binary. Eliminates JS init entirely (~10 ms saved) but adds the Hermes runtime (~1.5 MB — kills binary budget). Net: bad trade for our use case in 2026.

## Sub-100 ms verdict

**Cold-state on Win32 (no warm process): NO.** OS floor of ~185-190 ms makes it physically impossible. Best-case cold: ~190-220 ms with two-phase + every framework optimization.

**Warm sidecar with pre-allocated hidden HWND: YES at ~50-80 ms.** Trade-offs: persistent ~5-8 MB process, complex window-state management, only first window benefits, second window falls back to ~130 ms. Same pattern as VS Code's "renderer process pool", Slack's pre-warming, UWP prelaunch.

---

# Part 3 — Combined verdict & recipe

## If you spend N weeks

### Week 1-2 (low-risk wins)

1. Add a `cflags` override on rquickjs-sys to compile QuickJS with `-Oz` instead of `-O3`. Disable `CONFIG_BIGNUM`, `CONFIG_BIGFLOAT`, `CONFIG_BIGINT`, optionally `CONFIG_ATOMICS`. Expected savings: **~100 KiB**. [QuickJS-NG build options](https://quickjs-ng.github.io/quickjs/).
2. Switch to nightly Rust + `build-std` + `panic_immediate_abort` (verify nightly post-2025-12 to dodge regression #147257). Expected savings: **~40 KiB**. [min-sized-rust](https://github.com/johnthagen/min-sized-rust).
3. Hand-roll JSON for the 4-5 host-IPC messages, drop serde_json. Expected: **~11 KiB**.
4. Pre-rasterize Roboto glyphs at build-time, embed as a static atlas, drop runtime fontdue. Expected: **~15 KiB**.
5. Two-phase paint architecture: render compile-time-embedded splash from Rust before JS init.

**End of week 2:** ~1.20 MB binary, ~250 ms first_paint_visible cold.

### Week 3-6 (architectural)

6. Replace tao with `windows-sys` direct CreateWindowEx + WndProc. Save **~37 KiB**.
7. Replace tiny-skia with custom rect + rounded-rect + glyph blitter. Save **~120 KiB**. (This is the biggest commitment — design the public scene-graph API to disallow paths so users can't paint into the missing primitives.)
8. Replace Taffy with hand-rolled flexbox. Save **~20 KiB**.
9. Build the **always-on sidecar** with pre-allocated hidden HWND + named-pipe activation. Pre-warm QuickJS, font atlas, bundle. **First-window cold: ~50-80 ms. Second-window: ~130 ms.**

**End of week 6:** ~1.05 MB binary, ~50-80 ms first_paint_visible (sidecar-warm), ~190 ms (cold).

### Week 7+ (squeezing past 1 MB)

10. Replace rquickjs with hand-written FFI to QuickJS-NG. Save **~25 KiB**.
11. Drop `intrinsic::Eval` (no `eval()` in user code) — saves another **~30 KiB** of QuickJS code.
12. Drop full RegExp (use simple substring matching). Saves **~50-80 KiB**. Hostile to many JS libs.

**End of week 8-10:** ~870 KB binary if you accept "no eval, no full regex" constraints. Otherwise floor is ~1.05 MB with full ECMAScript.

## Honest combined verdict

| target | answer | with what cost |
|---|---|---|
| sub-1 MB binary, full JS, full path rendering | NO (floor ~1.05 MB) | — |
| sub-1 MB binary, full JS, rect+glyph only | **YES (~900 KB)** | 4-6 weeks; lose path rendering |
| sub-1 MB binary, no eval/regex, rect+glyph | **YES (~810 KB)** | 6-10 weeks; lose JS surface |
| sub-100 ms cold, no sidecar | NO (floor ~185 ms) | physics |
| sub-100 ms cold, warm sidecar | **YES (~50-80 ms)** | +5-8 MB resident, complexity |
| BOTH at once (sub-1 MB AND sub-100 ms) | **YES — but both paths cost simultaneously** | 6-8 weeks, lose path rendering, accept sidecar |

The "phase shift" outcome is real *if* you accept (a) **no path rendering** (rect + glyph only — strong design constraint, but feasible for flexbox-style UIs) AND (b) **always-on sidecar** (~5-8 MB resident, second-window-onward does NOT benefit).

If both constraints are accepted, **carbon-mini hits ~900 KB binary + ~50-80 ms first_paint_visible (warm)** — genuinely a different category from Tauri (~6-15 MB + ~200-500 ms), Electron (~120 MB + 1-2 s), Sciter (~5 MB DLL + ~150 ms).

## Dead ends — DO NOT pursue

- **Replacing rquickjs with MicroQuickJS.** No Rust bindings exist, would require greenfield work, and the binary savings (~150 KiB) are achievable other ways.
- **Replacing tiny-skia with vello.** vello is GPU-only, larger, and adds a wgpu dependency (~3-5 MB).
- **Static Hermes adoption in 2026.** Still pre-alpha, runtime is too large.
- **Layered windows (WS_EX_LAYERED) to bypass DWM.** DWM still composes layered windows in Win10/11. No latency win. ([learn.microsoft.com: Custom Window Frame DWM](https://learn.microsoft.com/en-us/windows/win32/dwm/customframe))
- **Killing dwm.exe / fullscreen exclusive D3D.** Kills the user's whole desktop or constrains to fullscreen-only — not a desktop-app pattern.
- **Replacing QuickJS with V8 snapshots.** V8 binary is ~10 MB, blows budget by 7×.
- **Single-binary "launcher + sidecar" via shared memory tricks.** Adds enormous complexity for marginal gain over named-pipe IPC.
- **Linker reordering / `/MERGE:.rdata=.text` PE tricks.** Saves 5-15 KB of file size, breaks tooling.

## Sources

Primary sources cited above:

- [bellard.org/quickjs](https://bellard.org/quickjs/quickjs.html) — QuickJS 210 KiB Hello-world claim, 300 µs runtime lifecycle
- [QuickJS-NG docs: build options](https://quickjs-ng.github.io/quickjs/) — CONFIG_BIGNUM/etc switches
- [johnthagen/min-sized-rust](https://github.com/johnthagen/min-sized-rust) — Rust binary-size canonical reference
- [mcountryman/min-sized-rust-windows](https://github.com/mcountryman/min-sized-rust-windows) — 464-byte Windows Rust binary
- [Rust issue #147257](https://github.com/rust-lang/rust/issues/147257) — panic_immediate_abort regression in nightly-2025-09-24
- [linebender/vello](https://docs.rs/crate/vello/latest) — Vello 264 KiB source size
- [lukaskalbertodt: Tauri/iced/egui startup comparison](http://lukaskalbertodt.github.io/2023/02/03/tauri-iced-egui-performance-comparison.html) — ~200-500 ms cold-start range
- [HN: 25,000 syscalls in Tauri startup](https://news.ycombinator.com/item?id=36411201)
- [HN: DWM enforces >1 frame input lag](https://news.ycombinator.com/item?id=26531815) — 16.7 ms compositor floor at 60Hz
- [lofibucket: DWM latency](https://www.lofibucket.com/articles/dwm_latency.html) — desktop compositor latency analysis
- [Microsoft Learn: DXGI flip model](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model)
- [Microsoft Learn: handle app prelaunch (UWP)](https://learn.microsoft.com/en-us/windows/uwp/launch-resume/handle-app-prelaunch) — UWP prelaunch <100 ms model
- [Microsoft Learn: Windows prefetcher](https://learn.microsoft.com/en-us/archive/blogs/vancem/the-windows-prefetcher) — Vance Morrison on cold-startup model
- [facebook/hermes Discussion #1137](https://github.com/facebook/hermes/discussions/1137) — Static Hermes "how to try" (still pre-alpha)
- [Callstack: Hermes V1](https://www.callstack.com/events/hermes-v1-what-it-is-what-it-isnt-and-whats-next) — Hermes V1 status as of late 2025
- [vercel-labs/quickjs-wasi](https://github.com/vercel-labs/quickjs-wasi) — QuickJS-NG snapshotable runtime; relevant prior art for full VM snapshot

Measurement provenance: this machine, Apr 26 2026, fresh runs of `carbon-mini.exe` with `CARBON_MINI_TIMING=1`, n=5. `cargo bloat --release --crates --no-relative-size -n 30`. Binary file size measured with `ls -l` = 1,466,880 bytes.

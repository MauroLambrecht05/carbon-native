# 02 — Binary size and cold start

This epic has one job: get the kernel binary `carbon-mini.exe` from where it is today (about 6.3 MB) to where it has to be for v1.0 (under 1.5 MB), without making startup or steady-state performance worse along the way. Every kilobyte saved is a kilobyte that doesn't have to be downloaded, doesn't sit in the page cache, doesn't touch the icache, and doesn't take part of a 2020-laptop's first-launch latency budget.

The 1.5 MB number is not arbitrary. See `00-the-frame/the-five-load-bearing-bets.md` (Bet 1). If we relax it, we're indistinguishable from Tauri (3–8 MB) or Slint (5–15 MB), and the architectural differentiation evaporates. If we hit it, we're the smallest credible desktop framework on the market and that's a real marketing line.

This is a build initiative, not a feature initiative. There is a measurable target. The work breaks into specific, plannable chunks. The end state is a binary you can `dumpbin /HEADERS` on and verify the size. There's relatively little open-question territory here — most decisions are "do this" or "don't do this" rather than "pick option A vs B."

## Where the size goes today

Approximate breakdown of the 6.3 MB:

- **wgpu** with `dx12+wgsl` features — about 2.5 MB. Used only by the canvas plugin.
- **`image` crate** plus its format decoders — about 0.8 MB. Should belong to the `carbon-image` plugin.
- **`cpal`** plus audio bindings — about 0.4 MB. Should belong to the `carbon-audio` plugin.
- **`tokio`** plus async machinery — about 0.3 MB. Possibly entirely removable from the kernel.
- **tiny-skia** — about 0.7 MB. Stays.
- **`rquickjs`** + QuickJS — about 0.7 MB. Stays.
- **`tao`** (windowing) — about 0.4 MB. Stays.
- **`taffy`** (layout) — about 0.3 MB. Stays.
- **`fontdue`** + bundled font data — about 0.2 MB. Stays.
- **Everything else** (serde, toml, lz4_flex, libloading, anyhow, etc.) — about 0.4 MB.

Of the 6.3 MB, the four "should-be-plugins" entries (wgpu, image, cpal, tokio) total about 4.0 MB. Removing them puts the kernel at approximately 2.3 MB. Linker hardening (`--icf=safe`) and other small wins can chip another 200–500 KB. **The realistic v1 number is around 1.7–1.9 MB.** Hitting exactly 1.5 MB is a stretch goal that requires either accepting some functionality cuts or finding additional savings elsewhere.

That math says: this epic is a multi-phase project, not a one-pass-and-done.

## What this epic covers

Everything that affects either the size of the shipped kernel binary or the cold-start time-to-first-frame. The two are coupled — smaller binary means fewer pages to fault in, which means faster cold start — but they're tracked separately because they fail differently. A binary can be small but slow (over-aggressive `opt-level=z`) or fast but bloated (LTO disabled).

Specific deliverables:

- **Extract wgpu, audio, and image-decoders to plugins.** The biggest single chunk of size to recover. Three separate but parallel tasks.
- **Make decisions on compiler and linker flags.** opt-level (z vs s vs 3), LTO (fat vs thin), codegen-units (1 vs many), --icf=safe (yes), strip (yes).
- **Decide whether tokio belongs in the kernel.** Probably no, but needs profiling to confirm.
- **Pre-fault key memory regions on a worker thread post-init.** Removes cold-cache page-fault stalls from the first-frame path.
- **Pick an allocator.** mimalloc as global allocator is the cheap leverage.
- **Wire up Tracy zones.** Without measurement we're prioritising blind. This is the foundation for everything else in this epic.
- **Catch regressions.** CI gate on binary size and cold-start. Without this, the wins erode silently over time.

## What this epic does NOT cover

- **Per-frame paint-time optimization** (damage tracking, subtree caching, etc.). That's `16-performance-baselines/` — same author of source material, different concern. Cold-start is "from `execve` to first frame"; per-frame is "from second frame onwards."
- **Build-pipeline performance** (Babel time, bundler time, etc.). That's `05-build-pipeline/`. Different binary's size; different concern.
- **JS engine perf**. The bytecode-loading optimization is partially done already (we ship `.qbc.zst`); the rest is in `05-build-pipeline/`.
- **Plugin runtime cost**. Plugin call latency is `03-plugin-system/`.

## Files in this epic

- **`extract-wgpu.md`** — biggest single win. Move the canvas/3D path into the `carbon-canvas` plugin.
- **`extract-audio.md`** — move cpal and audio decoders into `carbon-audio`.
- **`extract-image-decoders.md`** — move the `image` crate into `carbon-image`.
- **`allocator-choice.md`** — **CHOICE.** mimalloc, system, hardened, or per-thread custom?
- **`compiler-flags-choice.md`** — **CHOICE.** `opt-level=z` vs `s` vs `3`. Tradeoffs and what each buys post-extraction.
- **`linker-flags.md`** — `--icf=safe`, RELRO, BIND_NOW, ASLR HE, etc. Mostly free wins.
- **`tokio-investigation.md`** — **CHOICE.** Does tokio belong in the kernel? Investigation-driven; depends on Tracy.
- **`prefault-and-warmup.md`** — `MADV_POPULATE_READ` / `PrefetchVirtualMemory`. Small but real win.
- **`tracy-instrumentation.md`** — the foundation. Without it, we're guessing.

## What carbon-mini contains and what it doesn't

Already settled (per `00-the-frame/`): the kernel contains windowing (tao), layout (Taffy), text rasterization (fontdue), CPU pixel rasterization (tiny-skia), the JS engine (rquickjs), the bundle loader, and the plugin loader. Not negotiable.

Stuff that should not be in the kernel: anything that any application could conceivably not need. Audio, image decoding, GPU canvas, networking, storage, system tray, notifications, OS keychain. Each goes into its own plugin.

The reason this is worth restating: the source material in `carbon-ideas/features/architecture/` is full of proposals that would *grow* the kernel (storage in-kernel, networking in-kernel, AccessKit in-kernel — see the open question in `07-renderer/accesskit-strategy.md`). Each of those individually sounds reasonable. The collective effect is that the kernel becomes a 4 MB Tauri-shape thing with no architectural differentiation.

## Reading order

If you've never thought about this epic before, read in order: `extract-wgpu.md` → `extract-audio.md` → `extract-image-decoders.md` → `tracy-instrumentation.md` → `compiler-flags-choice.md` → `allocator-choice.md` → `linker-flags.md` → `tokio-investigation.md` → `prefault-and-warmup.md`.

The first three are the bulk of the size work. Tracy comes next because everything after that depends on having measurement.

## Status snapshot

- Today's binary: 6.3 MB.
- Profile flags today: `lto=fat, codegen-units=1, panic=abort, strip=symbols, opt-level=z`. (See `compiler-flags-choice.md` — `opt-level=z` is currently correct given the budget pressure but is worth re-examining once the extraction work is done.)
- Cold-start time: not yet measured. (Tracy work is `tracy-instrumentation.md`, P0.)
- `--icf=safe`: not yet enabled. Free 1–8% size win.
- Allocator: system default. mimalloc swap is a one-line change with measurable upside.

## What v1.0 success looks like

Binary under 1.7 MB. Cold-start to first frame under 100 ms on a 2020-laptop with warm cache, under 250 ms cold cache. Idle CPU under 0.5%. Idle memory under 80 MB RSS. CI guards in place that fail any PR that regresses any of these by more than 10%.

Stretch: 1.5 MB, 60 ms cold, 60 MB RSS. Worth attempting; not worth painting ourselves into a corner over.

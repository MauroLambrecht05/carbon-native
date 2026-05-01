# Glyph cache and bundled fonts

This file is the small-but-real part of the text-rendering story. `text-shaping.md` covers the multi-megabyte commitment to shaping pipelines (rustybuzz, cosmic-text, icu_bidi, font fallback). This file covers the cheaper layer below it: how individual glyph outlines become rasterized bitmaps, how those bitmaps are cached, and what fonts we bundle in the kernel.

The work here is small in the sense that none of it is architecturally controversial; it's mostly engineering polish. It's real in the sense that the polish, done right, removes the "first-paragraph stutter" that several rendering frameworks have written long postmortems about, and lets us ship a deterministic-rendering kernel that doesn't depend on whatever fonts happen to be installed on the user's machine.

The pipeline this file is about: shaped glyph runs (from cosmic-text) come in carrying glyph IDs and font references; we need to turn each (font, glyph ID, size) tuple into a pixel bitmap quickly enough that paint can run at 60 Hz on busy frames. The path is fontdue-or-similar for the rasterization, plus a cache so we don't re-rasterize the same glyph on every frame, plus a small bundled font set so common text renders identically on every platform without OS dependency.

## Where this fits in the renderer

Three caches matter for text:

The **paragraph cache** sits at the top of the text pipeline. It's keyed by (string, font specification, width constraint) and stores the cosmic-text laid-out paragraph: glyph runs, line breaks, positions. Cache hits skip shaping entirely. This is `text-shaping.md`'s territory.

The **shape cache** is internal to cosmic-text. It caches the result of running rustybuzz against a (text run, font, script, direction) tuple. Most of cosmic-text's perf comes from this. Out of our hands; cosmic-text manages it.

The **glyph cache** is what this file is about. It sits at the bottom of the pipeline. It's keyed by (font, glyph ID, size, hinting mode) and stores a rasterized bitmap. Cache hits skip rasterization entirely; the bitmap is just blitted into the paint surface at the position the shaper produced. This is the smallest unit of caching, the most universally hit, and the most performance-critical because it runs on every text rendering operation.

A typical frame rendering text might shape 100 glyph runs (paragraph cache miss), produce 1000 glyphs total, look up each one in the glyph cache, hit on 990 of them, rasterize 10. The 990 hits are on the order of 10 nanoseconds each (a hashmap lookup); the 10 misses are 50–500 microseconds each (depending on glyph complexity). The cache makes text rendering feel free; without it, the rasterization cost dominates.

## What `fontdue` gives us today

`fontdue` is the pure-Rust glyph rasterizer in our kernel today. It accepts TrueType and OpenType font files, parses the glyph outlines, and rasterizes outlines into 8-bit alpha bitmaps. It supports basic hinting (the per-glyph adjustments that make small text crisp on 1× displays). It is around 200 KB compiled.

What it doesn't do: shape (handled separately), do color font formats (COLR/CPAL color emoji, CBDT bitmap emoji), do subpixel positioning beyond what the rasterizer can produce, do font subsetting, do hinting at the level FreeType does (FreeType's hinting is more sophisticated, and is what most browsers use). For our workloads, fontdue's quality is acceptable on 2× displays and slightly worse than FreeType on 1× displays. The trade-off was made in favor of pure-Rust + small binary; we live with it.

`fontdue`'s alternatives in the Rust ecosystem are `ab_glyph` (similar shape, slightly different API), `rusttype` (predecessor, less actively maintained), `swash` (Linebender's, which also does shaping — paired with parley, it's a coherent stack but bigger). For our v1.0 commitments, fontdue is fine. We'd revisit if we found specific quality issues that mattered to a real workload.

## The glyph cache: design

The cache is a hashmap from (font ID, glyph ID, pixel size, hinting mode) to a rasterized bitmap. Each bitmap is a small allocation (a 16×16 to 64×64 alpha buffer, plus metadata for the glyph's bearing and advance). On a typical English UI, the cache holds 100–500 entries — the alphabet at body and chrome sizes, plus punctuation, numbers, and a handful of symbols. On a CJK-heavy UI the cache can grow to several thousand entries because CJK character sets are large; even so, the total memory cost is on the order of a few MB.

The cache is bounded: when entries exceed a configurable limit (say, 16 MB), eviction runs LRU. Eviction triggers re-rasterization on the next miss; the cost is amortized.

The cache key includes pixel size, not point size, because the same glyph at 16 pt on a 1× display and 16 pt on a 2× display has different pixel dimensions and needs different rasterization. The shaper produces sizes in pixels (after applying display scale); the cache keys on those.

The hinting mode matters because hinted glyphs differ from unhinted glyphs. We probably default to hinted on; offer unhinted as an opt-in for snapshot determinism (hinting is slightly platform-dependent in some implementations, though fontdue's is consistent).

Subpixel positioning: a glyph at fractional pixel position — say, x = 12.3 — is rasterized either at integer position 12 (with the 0.3 pixel offset baked into the cache key, producing 4 sub-bitmaps per glyph for the 4 standard subpixel offsets) or at integer position 12 with no subpixel adjustment. The first is higher-quality, costs 4× more cache entries; the second is simpler. Pick the second for v1; revisit if quality complaints arise.

## Pre-rasterization at startup

A useful optimization, free for the asking: pre-rasterize ASCII printable characters (codepoints 0x20 through 0x7E, ~95 glyphs) at the body and chrome sizes (say, 14 pt and 16 pt at 1×, 28 pt and 32 pt at 2×) during init. This populates the cache with the glyphs the first paragraph of text in any English-language UI is going to need. The first-paragraph render goes from "rasterize 95 glyphs, 50 microseconds each, 5 ms" to "look up 95 cached glyphs, 10 nanoseconds each, 1 microsecond." The first frame paints visibly faster.

The cost: ~100 KB of cache storage, ~5 ms of init time. Both are trivial.

The trade-off: we pre-rasterize ASCII even for apps that don't render English. For a Korean-only app, the pre-rasterized ASCII glyphs are wasted memory until they're needed (and they may be needed eventually, because the Korean app probably has English chrome — menu items, OS-supplied dialogs, etc.). Probably worth it.

The source material's `04-rendering-and-gpu.md` "Glyph cache and atlas packing" recommends similar pre-warming; it's one of the few items from that doc that ports cleanly to our world.

A more aggressive variant: pre-rasterize the entire bundled font's covered character set, at body sizes, into a cache that ships in the bundle (rather than computed at startup). Cost: a few hundred KB of bundle. Benefit: zero startup cost for first text. Probably overkill; the runtime version is cheap enough.

## Per-(font, size) glyph slabs

A small optimization. Allocating each glyph bitmap as its own little buffer produces fragmented memory and lots of small allocations. Allocating one large slab per (font, size) pair, and packing glyphs into it as they're rasterized, has better cache locality and fewer allocations. The slab is sized based on the expected character count (say, 4 KB to start, growing as needed).

This is a perf optimization, not a correctness one. It's the kind of work that would land if profiling showed the cache's allocation cost was meaningful. Probably not v1.0; flag as v1.x if and when measurement shows it matters.

## What fonts we bundle

This is the design question with the largest binary-size implications.

**Option 1: bundle a Latin-only font.** A clean Latin-Cyrillic-Greek-IPA font like Inter or Roboto, around 200 KB. Covers most European languages, doesn't cover CJK or RTL. Apps that need CJK or RTL fall back to OS fonts (which means platform variation; the same string renders differently on macOS vs Windows).

**Option 2: bundle a multi-script font subset.** A subset of Noto Sans covering Latin, Cyrillic, Greek, basic CJK (a few thousand most-common Han characters), basic Arabic, basic Hebrew. Around 1–2 MB depending on subset size. Covers most v1 commitments without OS fallback for those scripts.

**Option 3: bundle the full Noto family.** Noto Sans CJK alone is ~4–8 MB depending on flavor. Full Noto coverage is multi-MB. Not feasible against the kernel-size budget.

**Option 4: bundle nothing; rely entirely on OS fonts.** Smallest binary; least determinism. The same JSX renders differently on different machines. Snapshot tests are useless. This contradicts the "deterministic rendering" property we get from picking tiny-skia.

The probable v1 answer is Option 2: a curated multi-script Noto subset of ~1 MB, covering the v1 script commitments (Latin, Cyrillic, Greek, basic CJK, basic Arabic, basic Hebrew). Apps that need scripts beyond that (full Indic, Thai, Khmer, Mongolian, color emoji, Japanese kana with full hiragana/katakana coverage, etc.) ship a font as an asset and reference it from the JSX.

The exact subset is a tuning decision. Start with the GB18030 / JIS / KSC core for CJK; the Arabic and Hebrew core; ASCII; the Cyrillic core for Russian/Ukrainian/Bulgarian; the Greek core. Iterate based on what real apps need.

The font subsetting tool: `fonttools` (Python) or `harfbuzz-subset` (C, has Rust bindings via `rustybuzz`'s ecosystem). Subset at build time; ship the subset; ignore the unsubsetted source font. The build pipeline runs the subsetter as part of producing the kernel binary's embedded resources.

## Font fallback policy

Bundled fonts cover the v1 scripts. For everything else (and as a safety net for the bundled subset's gaps), font fallback runs through cosmic-text and looks at:

1. The bundled fonts (always available).
2. Fonts referenced by the app (via asset() or similar — see `06-dsl/` for the syntax).
3. OS-installed fonts (enumerated via OS-specific APIs; `font-kit` is the cross-platform Rust crate that does this).

If a glyph isn't in any of the above, we render `.notdef` (the tofu rectangle). This is the same behavior browsers have. Better than crashing.

For deterministic-rendering purposes (snapshot tests), the OS-installed-fonts step is a problem — it makes the rendering depend on the test machine's font installation. The mitigation: in test mode, disable OS fallback. Snapshots test only what the bundled fonts cover; tests for app-specific assets reference the asset directly. This is fine for a v1 test suite.

## The TextInput cursor

Worth a specific note because it's a hot path. A blinking text-input cursor is a thing that re-paints once per frame for the duration of the cursor's blink animation. With damage tracking (`damage-tracking.md`) this is a small dirty rect — the cursor's bounds — and the paint is essentially "fill a 1-pixel-wide rectangle in the input's foreground color." No glyph cache involved.

The interaction with shaping: when the cursor moves through text (typing, selecting), the shaped paragraph may need updating. We re-shape on edit; we don't re-shape on cursor-position change. The cursor position is computed from the shaped paragraph's character-to-pixel mapping.

## Failure modes

**Cache thrashing.** A UI that uses many fonts at many sizes can blow the cache budget; eviction churn means lots of re-rasterization. Mitigation: bound the cache, document the budget, monitor in Tracy.

**Bundled-font versioning.** If we update the bundled font (a new Noto release, a different subset), snapshot baselines need regeneration. The mitigation is to pin the bundled font version and treat updates as deliberate snapshot-affecting changes.

**License compliance.** Bundled fonts come with licenses (Noto is SIL OFL, which is permissive). We need to ship the license text with the binary or in the about-dialog. Standard open-source hygiene.

**Color emoji absence.** Without bundling color emoji (which is multi-MB), apps that try to render emoji get monochrome `.notdef` glyphs. This is jarring for users. The mitigation is the OS-fallback path — on macOS, Apple Color Emoji is always installed; on Windows, Segoe UI Emoji is always installed; on Linux, it depends. We pick up the OS color emoji font when available, render `.notdef` when not. Acceptable for v1.

## Effort estimate

The glyph-cache work is small.

Glyph cache with bounded LRU eviction: 1 week.

Pre-rasterization of ASCII at body sizes during init: 2 days.

Font subsetting in the build pipeline: 1 week.

Font-fallback chain integration with cosmic-text: 1 week.

Snapshot test infrastructure for text rendering: covered in `headless-and-snapshot-tests.md`.

Total: ~3 weeks. None of this is the critical path; it's polish work that lands alongside the larger text-shaping integration.

## Open sub-questions

1. **Bundled font choice.** Inter vs Noto Sans vs something else. Inter is widely admired aesthetically; Noto has the multi-script story. Probably Noto subset.

2. **Subset coverage.** Exactly which characters land in the bundled font. The CJK subset alone has dozens of decisions (top 3000 characters? GB18030 minimum? JIS X 0208?). Empirical, iterate based on what real apps need.

3. **MSDF (multi-channel signed-distance-field) glyph rendering.** MSDF lets one rasterized glyph scale to any size, saving memory at large sizes at the cost of some quality at small sizes. Worth investigating if memory becomes a constraint; not v1 priority.

4. **Color emoji.** As above, defer to v1.x. Maybe ship as a `carbon-emoji` plugin if anyone asks.

5. **Font hinting policy.** Hinted-on by default; unhinted-mode for deterministic snapshot tests. The exact hinting algorithm fontdue uses vs FreeType — does it matter for our workloads? Probably not.

6. **Subpixel positioning.** As noted, integer-position-only for v1. Revisit if quality complaints arise.

7. **Font cache persistence across runs.** Pre-rasterized glyphs could be persisted to disk and loaded on next launch, skipping the init pre-rasterization step. Probably not worth it — init is already fast — but flagged for completeness.

8. **TLS-to-the-cache.** The glyph cache is shared across threads or per-thread? The kernel renders on a single thread for v1; non-issue. If we ever go multithreaded for paint, revisit.

These are notes; none is a v1 blocker.

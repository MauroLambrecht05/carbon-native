# Text shaping

This file is the brief for the single largest hidden engineering bill in carbon-native. The source material in `carbon-ideas/features/architecture/05-rendering-and-gpu.md` and `04-rendering-and-gpu.md` mentions text shaping in passing and largely shrugs it off, on the assumption that we'd inherit HarfBuzz from Skia's bundle. We don't have Skia. We have `tiny-skia`, which is a rasterizer, not a shaper. We have `fontdue`, which is a glyph rasterizer, not a shaper. The shaper is the thing we have to build, integrate, or commit to ourselves, and the cost of doing so is multiple megabytes of binary, several engineer-months of work, and an open commitment to ongoing maintenance because Unicode keeps adding scripts.

If a developer can read this file and come away thinking "ah, this is a real piece of work, not a hand-wave," it's done its job. The bill is real; it's not optional; it can't be punted past v1 without making carbon-native unshippable for ~25% of potential users (the part of the world that types in CJK, RTL, or Indic scripts).

## What "text shaping" actually means

A naive renderer does this: take a string of characters, look up each character's glyph in the font, draw the glyphs left-to-right at fixed positions. This works for English. It does not work for almost anything else.

Real text rendering requires three coupled subsystems:

**Bidirectional analysis.** A line of text containing both left-to-right and right-to-left characters needs to be split into runs and reordered for display. The string `"Hello مرحبا world"` is stored in memory in logical order (the order you'd type it) but displayed in visual order (the order it appears on screen, where the Arabic word's first character appears at the right end of the Arabic run, not the left). The Unicode Bidirectional Algorithm (UBA, Unicode Annex #9) defines exactly how this works. It is not a one-line algorithm. It is several pages of "in this case the embedding level is X, in this case the directional run boundary is Y."

**Script-aware shaping.** Within a run, turning characters into glyphs is not a one-to-one mapping. Arabic letters change shape based on their position in a word (initial, medial, final, isolated) — the letter `ع` has four distinct glyphs depending on what's around it. Devanagari (Hindi, Marathi, Sanskrit) has conjunct ligatures: `क्ष` is logically three Unicode codepoints (`क`, `्`, `ष`) but renders as a single glyph called a conjunct. Korean Hangul can be precomposed (one codepoint, one glyph) or decomposed (three codepoints, one glyph composed by the shaper). Thai has tone marks that visually stack above or below consonants but logically precede or follow them. CJK (Chinese, Japanese, Korean) text often uses ligatures for common compounds, vertical writing modes, and full-width vs half-width forms. Mongolian is written vertically and has its own positional shaping.

The reference implementation of script-aware shaping is HarfBuzz. HarfBuzz is what Chrome, Firefox, Skia, FreeType, Pango, and Apple's CoreText use (or their close cousins). It's a C library, around 1–2 MB compiled. It implements OpenType shaping for every script Unicode supports. It is, plausibly, the single most-deployed piece of typography software on Earth.

**Font fallback.** Almost no font covers every Unicode script. A typical font has Latin, maybe a few other European scripts, maybe basic CJK if it's a CJK font. When a string contains characters the chosen font doesn't have, you have to fall back to another font. The fallback chain is OS-specific: macOS has a fallback algorithm via `CTFontCreateForString`; Windows has DirectWrite's `IDWriteFontFallback`; Linux has fontconfig. Browsers maintain their own fallback chains. Without fallback, missing glyphs render as `□` ("tofu") or blank space.

All three subsystems have to work together. You first do bidi analysis to split into directional runs, then split runs by script, then for each script run pick the font (with fallback), then shape that run with the appropriate script-specific OpenType feature set, then rasterize the resulting glyphs, then position them on screen. This is a pipeline, and every stage has to be correct, and every stage has to be fast enough to run for every text node in the layout pass.

## What we have today

`fontdue`. That's it. `fontdue` is a pure-Rust glyph rasterizer; you give it a glyph outline (or a glyph ID and a TrueType/OpenType font) and it gives you a bitmap. It does not shape. It has no bidi. It has no font-fallback. It does not know about scripts. The `kitchen` app and the demo apps render Latin text correctly because Latin doesn't need shaping — characters map one-to-one to glyphs in left-to-right order, and `fontdue` rasterizes each glyph independently.

If you type Korean into a `kitchen` text input today, what happens depends on what font is loaded. If the font has Hangul glyphs, you get them rasterized with no shaping — possibly correct for the precomposed Hangul case, definitely incorrect for the decomposed case. If you type Arabic, every letter renders in its isolated form regardless of position; nobody who reads Arabic will be able to read what you wrote. If you type a mixed-direction line, the characters render in storage order, which is wrong.

This is the state we cannot ship at v1.

## The Rust ecosystem and what it gives us

The good news: the Rust text-shaping ecosystem has matured significantly in the last three years. The bad news: it's not as cohesive as the Skia-on-GPU stack would have been; we have to assemble pieces.

Three credible stacks exist.

**`rustybuzz` + `cosmic-text`.** `rustybuzz` is a pure-Rust port of HarfBuzz, maintained by the same author as `tiny-skia` (RazrFalcon). It tracks HarfBuzz upstream, supports the same OpenType features, and is API-compatible with HarfBuzz where it matters. It's around 400 KB compiled. It does shaping; it doesn't do bidi or layout. `cosmic-text` is the higher-level layout-and-shaping library, used by the Cosmic Linux desktop, Iced, and Slint's recent versions. It wraps `rustybuzz` for shaping, integrates `unicode-bidi` for bidirectional analysis, handles font fallback, manages glyph caches, and produces laid-out glyph runs ready to rasterize. Combined, `rustybuzz` + `cosmic-text` is around 1–1.5 MB depending on how much you use.

**`parley` (Linebender).** `parley` is the Linebender team's text-layout library, paired with `swash` for shaping. Swash is the third major Rust shaper, also script-aware, with a slightly different API shape than HarfBuzz. Parley handles bidi, layout, hit-testing, and inline rich-text styling. The Linebender team maintains `vello`, `kurbo`, `parley`, and others as a coherent stack, and Parley is what Vello-based UIs use for text. Parley is around 200 KB; swash is around 500 KB; total around 1 MB.

**Platform-native shaping.** macOS exposes CoreText; Windows exposes DirectWrite; Linux has Pango plus fontconfig plus HarfBuzz. We could call into the OS APIs and not bundle a shaper at all. Binary cost: zero (the OS provides). Engineering cost: three different APIs, three different sets of bugs, three different fallback algorithms, none of them deterministic across platforms. Snapshot tests would be useless because the same string would shape differently on macOS than on Windows. The OS-native approach is what Tauri does for free (it inherits the WebView's shaping); for us it's a much bigger commitment because we'd need to wrap three native APIs and the result still wouldn't be cross-platform-deterministic.

The choice between rustybuzz+cosmic-text and parley+swash is mostly aesthetic; both are credible; both are actively maintained; both produce the same output (within a few sub-pixels) for the same input. The triage synthesis (`_archive/00-triage-synthesis.md§Net priority commitments TEXT-1`) names rustybuzz + cosmic-text + icu_bidi as the assumed stack, on the basis that rustybuzz tracks HarfBuzz directly (so the script coverage is provably what HarfBuzz provides). That's the working assumption for this brief; parley + swash is a credible alternative we'd revisit if we hit a specific problem with cosmic-text.

`icu_bidi` (or its successor in the `icu4x` family) is the bidirectional algorithm. Around 100–200 KB. Required for any RTL or mixed-direction text.

## What this all costs in binary size

The text-shaping pipeline, fully assembled with the rustybuzz+cosmic-text+icu_bidi+font-fallback stack, is approximately:

`rustybuzz`: ~400 KB. `cosmic-text`: depends on configuration, but typically 300–500 KB once you include its glyph cache and font management. `icu_bidi` (or `unicode-bidi`): ~100–200 KB. The font-fallback infrastructure: ~100 KB of code plus whatever fonts we bundle. Bundled fonts: this is where it gets large — see `glyph-cache-and-fonts.md` for the bundled-font story, but plausibly 200 KB to 2 MB depending on script coverage.

Sum: 1.0–3.0 MB additional kernel cost on top of fontdue, with the high end including substantial bundled fonts.

This is meaningful against the 1.5 MB kernel budget. It's also genuinely necessary. The trade-off:

If we accept the upper end (~3 MB) we have a complete, deterministic, cross-platform text pipeline that handles every script in Unicode. The kernel grows to ~4 MB or more, depending on the rest of the budget. This contradicts the framing.

If we accept the lower end (~1 MB) we have a pipeline that handles the major scripts (Latin, Cyrillic, Greek, basic CJK, basic Arabic, basic Hebrew) with bundled fonts, and falls back to OS fonts for everything else. The kernel grows to ~2.5 MB, still over budget but plausibly closeable.

If we punt on bundled fonts entirely and rely on OS fonts everywhere, we save 200 KB to 2 MB but lose determinism (the OS font for "Noto Sans CJK" varies by version and distro) and lose offline-ness (a sandboxed app may not have access to the system font directory).

The probable v1 answer is the middle option: bundle a small set of fonts that covers the major scripts (a single Noto Sans subset, for instance), and rely on OS fonts as fallback for the rest. We accept that the kernel ends up larger than 1.5 MB if shaping is in-kernel, OR we move shaping into a `carbon-text` plugin and let apps that don't need extensive shaping (a Latin-only utility, for instance) skip it.

Whether to make `carbon-text` a plugin is a real open question. The argument for: it's big, only some apps need full coverage, plugin-extracting it preserves the size budget. The argument against: text rendering is needed by every app, by definition; making it a plugin means every app must declare it, and "every app must declare X" is the same as X being in the kernel just with extra ceremony. The triage synthesis came down on "in-kernel," but it's worth noting that if the size pressure becomes acute, "extract shaping to a plugin" is a real lever.

## The work, broken down

The end-to-end shaping pipeline in carbon-native, assuming rustybuzz+cosmic-text+icu_bidi:

When a text node enters layout, we need its measured size. The size depends on shaping (a Korean text node with the same character count as a Latin one will measure differently). So shaping happens at layout time, not paint time. cosmic-text exposes a layout API that takes a string, a font specification, and a set of constraints, and produces a laid-out paragraph: a sequence of laid-out lines, each containing positioned glyph runs, each glyph run referencing a font and a glyph ID and a baseline-relative position.

The shaper output is cached. Once a string has been shaped under a particular font and width constraint, the result is stable; re-shaping the same input is wasted work. The cache is keyed by (text content, font specification, width constraint) and stores the laid-out paragraph. Cache hits are cheap; cache misses run the shaper, which is microseconds-to-milliseconds depending on text length and complexity. The cache is bounded; eviction is LRU.

At paint time, the laid-out paragraph is iterated; for each glyph run, we render glyphs from the appropriate font's cached rasterizations, positioned at the run's positions. The glyph rasterizations come from `fontdue`-or-similar; the cache is per-(font, glyph ID, size). This is the third cache in the text pipeline (paragraph cache, shape cache, glyph cache); see `glyph-cache-and-fonts.md` for the glyph cache.

Font fallback runs during shaping. cosmic-text's fallback API takes a primary font and falls back through a chain when characters aren't covered. The chain is constructed from (a) the app's specified fonts, (b) bundled fonts, (c) optionally OS-installed fonts. The chain is per-script; if the chain doesn't include any font that covers the script, the renderer emits a "missing glyph" indicator (typically `.notdef`, a tofu rectangle).

Bidi runs at the start of the pipeline. icu_bidi takes the input string, computes embedding levels per character, and produces a sequence of directional runs. cosmic-text consumes the runs and feeds each run to the shaper with the appropriate direction.

The integration with reactivity: when a text node's content changes (a signal write), the cached paragraph for that node is invalidated. The next layout pass re-shapes. With damage tracking (`damage-tracking.md`) the re-paint is scoped to the node's bounding rect.

The integration with IME: when the user types via an IME (Pinyin, Wubi, IBus, MacIM, Microsoft IME), there's a composition phase where partially-typed input is shown in a special composition window or inline. The OS sends the kernel composition events; we display the in-progress composition; we commit when the user confirms. IME handling is OS-specific; the kernel surfaces composition state to the app via input events; the rendering of composition state runs through the same shaping pipeline. The bad-practises doc (`bad practises/03-webview-and-native-rendering.md§5`) flags IME as a top-five thing-not-to-skip; it ships in v1.

## The IME story specifically

IME deserves its own subsection because it's the place where text-shaping rubber meets the reality of typing in a non-Latin language. Roughly 25% of desktop users worldwide use an IME for some or all of their typing. Without IME, those users cannot use the app at all; they can't type their own name, can't search in their language, can't fill in forms.

The OS APIs:
- Windows: TSF (Text Services Framework), or the older IMM32 API.
- macOS: NSTextInputClient protocol.
- Linux: IBus, fcitx, or the X-server-level XIM (legacy).

`tao` exposes IME events on every platform; we receive composition-start, composition-update (with current composition string and cursor position within it), and composition-commit (with the committed text, which we insert into the input).

The text input components in the stdlib have to handle the composition state correctly: render the composition string with appropriate visual treatment (typically underlined or in a different color), position the IME candidate window relative to the input cursor (the OS asks us where to put it; we have to know the cursor's screen position), and commit on confirm. The shaping pipeline shapes the composition string as it changes, the same way it shapes any other text.

Testing IME is annoying. The OSes don't ship a "type Korean" CLI. CI tests for IME usually mean "we manually verified on a developer machine before each release." It is what it is. The mitigation is to rely on the underlying OS shaping events being correct (which they are; the OS vendors have decades of investment) and to not break the integration on the carbon side.

## What the source material got wrong, specifically

`carbon-ideas/features/architecture/05-rendering-and-gpu.md§D-045` proposes "HarfBuzz via Skia for shaping, ICU for segmentation, OS APIs for font fallback" as the verdict. This is not applicable: we don't have Skia, so we don't get HarfBuzz from Skia. It's also not the worst proposal — the ingredients (HarfBuzz-equivalent for shaping, an ICU-equivalent for bidi/segmentation, OS APIs for fallback) are roughly right; we just have to source them ourselves. Which is what `rustybuzz` + `icu_bidi` + per-platform fallback does.

`carbon-ideas/features/security/13-renderer-security.md§Font parsing` proposes choosing between "Skia's bundled HarfBuzz + FreeType" and "ttf-parser + rustybuzz." Without Skia, the choice doesn't exist; we use the second option by default. The security argument for memory-safe font parsers (HarfBuzz/FreeType have a long CVE history; the Rust replacements don't, by language construction) is real and is a free win we get from picking pure-Rust crates.

`carbon-ideas/features/performance/04-rendering-and-gpu.md§Glyph cache and atlas packing` describes Skia's GPU glyph atlas, MSDF rendering, and "pre-warming" patterns. The MSDF and GPU-atlas ideas don't apply to us (no GPU). The pre-warming idea does: pre-rasterize ASCII at body sizes during init, so first-paragraph render is fast. That lives in `glyph-cache-and-fonts.md`.

`bad practises/03-webview-and-native-rendering.md§10` says it correctly: "Drawing English text is `CanvasRenderingContext2D.fillText`. Drawing Arabic, Hindi, Thai, or even basic ligatures requires shaping (via HarfBuzz), bidi (via ICU), and a font fallback chain. Browsers do this for you; native renderers do not." We are a native renderer. We do not have a browser.

## What v1.0 commits to, what slips

v1.0 commits to:

Latin scripts (English, French, German, Spanish, Italian, Portuguese, Dutch, Nordic languages, Polish, Czech, Hungarian, Romanian, etc.). Cyrillic (Russian, Ukrainian, Bulgarian, Serbian). Greek. CJK at the basic level (Chinese Simplified, Chinese Traditional, Japanese, Korean) — including the IME pipeline. RTL at the basic level (Arabic, Hebrew, Persian) — including bidi and contextual shaping. Mixed-direction lines (a Latin string with embedded Arabic, etc.).

v1.0 ships these with bundled fonts that cover them, with rustybuzz+cosmic-text+icu_bidi handling the shaping pipeline, with per-platform IME integration, and with snapshot tests covering every script.

v1.0 probably *doesn't* commit to:

Vertical writing modes (Mongolian, traditional Chinese in vertical orientation). Devanagari, Bengali, Tamil, Telugu, Kannada, Malayalam, Gurmukhi, Gujarati, Sinhala, and other complex Indic scripts (we should test that they don't crash; we may not commit to perfectly-correct conjunct rendering). Thai's full tone-mark behavior. Color emoji (rendered as monochrome `.notdef` placeholder until a v1.x add-on covers it). Khmer, Lao, Burmese.

The line between "v1 ships" and "v1.x adds" is partly capacity, partly which scripts cosmic-text supports well today. The cosmic-text matrix needs auditing as part of the v1 work.

## Failure modes

**Performance regression.** Shaping can be slow if the cache is missing or the strings are long. The mitigation is the paragraph cache; profiling has to confirm cache hit rates are high in steady state.

**Determinism drift.** Different versions of rustybuzz or cosmic-text may produce slightly different shaping output, which would break snapshot tests. The mitigation is to pin versions in `Cargo.lock` and to update only deliberately, with snapshot baselines re-generated on update.

**Font-fallback inconsistency.** If we rely on OS fonts as fallback, the same string may render differently on different OSes. The mitigation is to bundle enough fonts to cover the v1.0 commitments without OS fallback for those scripts, and accept platform variation only for the v1.x scripts.

**Memory usage from caches.** Three caches (paragraph, shape, glyph) all cost memory. The combined budget needs bounds; eviction needs to be aggressive enough to keep idle RSS under the 80 MB target from `00-the-frame/the-five-load-bearing-bets.md`.

**IME bugs that we don't see in CI.** Hardest class. Mitigation is informal manual testing during release.

## Effort estimate

This is the largest single piece of engineering work in the entire renderer epic.

Stage 1: rustybuzz + icu_bidi integration; basic Latin/Cyrillic/Greek shaping with bidi-aware layout. Roughly 4 weeks.

Stage 2: cosmic-text integration for higher-level layout, line-breaking, font selection. Roughly 3 weeks.

Stage 3: CJK shaping, font fallback, OS-installed font enumeration. Roughly 4 weeks.

Stage 4: RTL shaping, contextual Arabic forms, mixed-direction line layout. Roughly 3 weeks.

Stage 5: IME integration on Windows, macOS, Linux. Roughly 4 weeks (per-platform work, hard to parallelize).

Stage 6: paragraph and shape caches with reactive invalidation. Roughly 2 weeks.

Stage 7: snapshot tests for every committed script; manual IME testing matrix. Roughly 2 weeks.

Total: roughly 22 engineer-weeks (5+ months for one engineer; ~2.5 months for two engineers working in parallel where the work allows). This is half the v1.0 renderer epic by engineer-week count.

## Open sub-questions

1. **rustybuzz+cosmic-text vs parley+swash.** Both stacks are credible. The triage synthesis assumes the first; the Linebender team's Druid-derived stack uses the second. We should pick one and commit; switching mid-implementation is multi-week pain. The choice is mostly aesthetic; we'd pick rustybuzz+cosmic-text on grounds of "rustybuzz tracks HarfBuzz upstream, so script coverage is HarfBuzz-equivalent."

2. **In-kernel vs `carbon-text` plugin.** The triage synthesis assumes in-kernel. If size pressure becomes acute (kernel won't fit under 1.7 MB even after wgpu/audio/image extraction), pulling shaping into a plugin is the lever. The cost: every app declares `carbon-text` in its `carbon.toml`, a small ergonomic regression. The benefit: kernel size drops by 1+ MB. Decide at v0.5 once Tracy and bloat numbers are concrete.

3. **Bundled font policy.** Which fonts ship in the kernel? Noto Sans is the obvious choice for Unicode coverage but Noto Sans CJK alone is several MB. A subset (Latin + Cyrillic + Greek + basic CJK) is plausibly 500 KB to 1 MB. The full Noto family is multi-MB. Tradeoff is determinism vs binary size. See `glyph-cache-and-fonts.md` for the bundled-font story.

4. **Color emoji.** Apple Color Emoji is roughly 10 MB. Noto Color Emoji is roughly 5 MB. We probably can't bundle either at v1. The options: render emoji as monochrome `.notdef`, render emoji using OS fonts where available, defer emoji entirely (apps that need emoji ship their own font as an asset). Probably defer for v1.0; revisit in v1.x.

5. **Subpixel positioning.** Some shapers produce sub-pixel glyph positions for higher fidelity. tiny-skia rasterizes at integer pixel boundaries; sub-pixel positioning produces sub-pixel translations of pre-rasterized glyphs at composite time. Whether to support this is a quality-vs-cost trade. Probably not v1.

6. **Vertical text.** Japanese vertical layout (`writing-mode: vertical-rl`), Mongolian. cosmic-text has limited support; rustybuzz can shape vertically; the layout-engine integration is more work. Probably not v1.

7. **OpenType feature opt-ins.** Stylistic alternates, ligatures, small-caps, lining figures — the things a typographically-rich CSS document would set via `font-feature-settings`. cosmic-text exposes these; the question is whether to surface them in the JSX style API. Probably basic-on (default ligatures), advanced features deferred.

8. **Font hinting policy.** Hinting is the per-glyph adjustment that makes small text crisp on low-DPI displays. fontdue supports hinting. On 2× displays it's mostly unnecessary; on 1× it matters. Probably autohint-on by default, opt-out for snapshot determinism.

These are open. The shape of the work is firm: build the multi-stage pipeline, pay the binary cost, ship the major scripts in v1.0, accept that complex Indic and color emoji are v1.x. There is no way to ship carbon-native to a global audience without doing this work, and no way to do it small.

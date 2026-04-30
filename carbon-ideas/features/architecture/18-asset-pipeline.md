# 18 — Asset Pipeline

Assets — images, fonts, blobs, bundled JSON — are the fastest cause of bloat in any app. The pipeline that processes them shapes both binary size and runtime perf.

---

## D-170 — Asset bundling

**Decision.** Build-time bundling, runtime fetch, or hybrid?

**Options.** Build-time (assets compiled into binary or sidecar); runtime fetch (CDN); hybrid.

**Deep dive.**

Build-time bundling provides offline-first, integrity-by-design, and zero-network-cost paint. The cost is binary size. Runtime fetch is the opposite: small binary, requires network, integrity by content hash.

Carbon's positioning is offline-first, so build-time is the default. Hybrid for assets that genuinely vary at runtime (user-generated content, dynamic imagery) — those are loaded via the explicit asset API, not the static `asset()` DSL construct.

**Verdict.** **Build-time content-addressed bundling; runtime fetch via explicit API.**

**Confidence.** High. **Rank.** ★★★

---

## D-171 — Asset addressing

**Decision.** Hash-based or name-based?

**Options.** SHA-256 hash; BLAKE3 hash; SHA-1 (legacy); name-based.

**Deep dive.**

Hash-based addressing makes assets immutable: the URL/path *is* the content's hash. This enables aggressive caching, deduplication across apps, and integrity verification.

BLAKE3 is faster than SHA-256 (~5×) on modern CPUs and just as secure. SHA-1 is deprecated. Name-based has no integrity story.

The hash is computed at build time and embedded in the asset bundle's manifest. The DSL's `asset("./logo.png")` lowers to a hash lookup, not a path lookup.

**Verdict.** **BLAKE3 hash-based addressing.**

**Confidence.** High. **Rank.** ★★

---

## D-172 — Lazy loading

**Decision.** Eager-load all assets, lazy on first reference, or predictive?

**Options.** Eager (load at startup); lazy (on first use); predictive (prefetch likely-needed).

**Deep dive.**

Eager loading bloats startup. Lazy is the default; the cost is first-use latency for an asset never seen before. Predictive prefetch — based on routing, scroll position, user history — can hide that latency.

For v1, lazy is sufficient. For v2, add a build-time annotation (`@needs("asset:logo.png:eager")`) for assets that should be in RAM at startup, plus a runtime API for dynamic prefetch.

**Verdict.** **Lazy by default; eager opt-in via annotation.**

**Confidence.** Medium. **Rank.** ★★

---

## D-173 — Image format pipeline

**Decision.** Decode at load or runtime?

**Options.** Decode-on-load (eager decode); decode-at-render; both with cache.

**Deep dive.**

Image decoding (PNG/JPEG/WebP/AVIF) is non-trivial CPU work. Decoding at first render adds latency to that frame; decoding at load adds latency to startup.

The right pattern: decode at first use (lazy), cache the decoded GPU texture, evict on memory pressure. For known-needed assets (the splash logo), pre-decode at startup or cache a pre-baked texture in the asset bundle.

For HDR / wide-gamut formats, the decode pipeline must preserve color metadata; sRGB-clamping at decode time is a common bug.

**Verdict.** **Lazy decode, GPU texture cache; pre-baked textures in bundle for known-eager assets.**

**Confidence.** Medium. **Rank.** ★★

# Asset Pipeline

## Why this is Tier 0

The DSL has `asset("logo.png")`. Today it presumably resolves a path. To be production-grade it has to *transcode, optimise, hash, bundle, and lazy-load* — at minimum. Vite+Rollup gave the web ecosystem this as table stakes; Flutter ships it via `pubspec.yaml` asset entries; Expo ships it via `expo-asset`. Without an asset pipeline, every Carbon app reinvents image scaling and font subsetting badly.

## Pillar location

New top-level folder: `assets/`.

```
assets/
├─ pipeline/       # core: graph of transforms, content-hashing, manifest
├─ transformers/   # one per asset class
│   ├─ image/      # libvips or image-rs; AVIF/WebP/PNG
│   ├─ font/       # subset via fonttools; emit .otf/.woff2 + .skfont cache
│   ├─ svg/        # parse → SkPicture; ship binary picture, not SVG text
│   └─ shader/     # SkSL compile + validate at build
└─ runtime/        # asset(...) resolver, streaming loader, hot-replace
```

## Recommendation: build at the engine boundary, not at the bundler boundary

Vite-style asset URLs (`import logo from "./logo.png"`) work for the web because the runtime is a browser. For Carbon, the runtime is Skia. Don't ship PNG bytes the engine has to decode every cold start; ship **a pre-baked Skia-friendly representation**. That's:

- Images → `SkImage`-encoded mipmaps in a single binary blob, indexed by content hash.
- SVGs → `SkPicture` serialised, not SVG text.
- Fonts → subsetted .woff2 + a precomputed glyph cache for the bundled glyph set.
- Shaders → compiled SkSL bytecode, validated against the engine's Skia version.

Result: app start time drops dramatically and the runtime never touches a PNG decoder. This is what Flutter does with its `flutter_assets` directory and it is one of the under-discussed reasons Flutter starts fast.

## `asset()` runtime contract

```ts
const logo = asset("logo.png");        // returns AssetHandle
draw Card() { image(logo, { x: 0, y: 0 }); }
```

`AssetHandle` is opaque, content-hashed, and resolves lazily. The build emits a manifest (`assets.json`) mapping logical paths to hashes + offsets in the bundle. At runtime the loader memory-maps the bundle and serves slices.

## Hot replacement

In dev: file watcher → re-run transformer → emit new asset → push hash change to engine via devtools protocol → engine swaps the slot in-place. Components don't re-render unless they read the asset (which they do via a signal-backed handle, so reactivity does the right thing).

## Streaming vs bundling

Default to bundling. Provide an opt-in streaming mode for large assets (videos, big PDFs) where the asset is fetched lazily from disk or HTTP. Streaming asset handles expose a `loaded()` signal so UIs can show progress without bespoke plumbing.

## v1 vs later

**v1:** images (PNG/JPEG/WebP), fonts (subset + cache), SVG → SkPicture, basic bundling, hot replace in dev.
**Later:** AVIF, video, shader pipeline (it can ship later because most apps don't need custom shaders), streaming, CDN-backed remote assets, partial subsetting per-route.

## Risks & dependencies

- Skia version coupling — pre-baked SkPictures and shaders are version-sensitive. Encode the Skia ABI version in the bundle; refuse to load mismatches.
- Build determinism — same input must produce same hash. Pin all transformer versions.
- Depends on: engine ABI stability, devtools protocol for hot replace.

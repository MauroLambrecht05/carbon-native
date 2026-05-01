# Asset pipeline

The asset pipeline is the smallest user-visible feature in this epic and one of the highest-leverage. `asset("./logo.png")` looks like a humble function call — a one-line construct the developer sprinkles wherever they reference an image, font, or bundled blob. Behind it sits the build-time machinery that decides which bytes ship in the bundle, how they're addressed, how they survive a refactor without invalidating the cache, and how the runtime resolves a hash back to a renderable handle. The construct is humble; the work it represents is the entire static-asset story of the framework.

This file is the feature brief. It describes the visitor that recognises the call, the resolution and hashing rules, the bundle layout, the manifest, the cap on size, and the seam between this pipeline and the cache (`build-cache.md`) that makes a `.png` change trigger rebuilds of importers without rebuilding everything.

The DSL-side semantic decisions — should we keep `asset()` at all, what about dynamic paths, what other recognition shapes the visitor supports — live in `06-dsl/asset-function.md`. This file is upstream of those decisions: given the call site exists, what does the build pipeline do with it.

## What `asset()` does, end-to-end

The developer writes:

```tsx
import logo from "./logo.svg";  // not this
const logo = asset("./logo.png"); // this
```

The DSL pass's visitor matches a call expression with callee `asset` and a single string-literal argument. At the call site:

1. Compute the absolute path: `<project>/src/components/logo.png` from the relative path in the source.
2. `fs.statSync` the absolute path. If missing, emit a structured error pointing at the source line with a remediation hint ("did you mean `./logoo.png`?" if a similarly-named file exists).
3. Reject paths that escape the project root. The project root is the directory containing `carbon.toml`; a path that resolves outside it is `AST002` with the remediation "use a static import or a runtime path."
4. Read the file's bytes. Compute BLAKE3 of the bytes; truncate to the first 128 bits; format as 16 hex characters.
5. Sniff the MIME type from the first 16 bytes. Reject formats not in the supported set (PNG, JPEG, GIF, WebP, SVG, TTF, OTF, WOFF2) unless the project's `carbon.toml` opts in via `[assets] extra_extensions = [...]`.
6. If the file is larger than 16 MB, reject with a clear error pointing at the source line and the file size, with a remediation hint suggesting either splitting the asset or using a runtime resource handle.
7. Record the asset entry (hash, absolute path, size, MIME, source location) into the build's `BuildContext.assets` table.
8. Rewrite the call site:

```ts
import { __asset } from "@carbon/dsl-runtime";
const logo = __asset("a3f9c1b2d4e5f607");
```

The hash is the only thing that survives into the lowered code. The original path is gone. The runtime never sees the path.

## Why content-addressed

The choice between path-addressed (`assets/logo.png`) and content-addressed (`assets/a3f9c1b2d4e5f607.png`) is settled by the source material (`carbon-ideas/features/architecture/18-asset-pipeline.md§D-171`) toward content-addressed for three reasons:

- **Cache stability.** A non-changed asset across builds keeps the same hash. The `__asset(...)` call site doesn't change. The importer's cache entry doesn't invalidate. Edits to source files don't touch the asset cache.
- **Refactor safety.** Renaming `logo.png` to `brand.png` doesn't invalidate the bundle entry if the bytes are unchanged. The hash is over content, not path.
- **Deduplication.** Two `asset()` calls in two different files referencing two different paths to the same image produce one bundle entry. This is free deduplication of the kind that path-addressed schemes get wrong (their two paths produce two entries).

The cost is that the source code references opaque hashes in the lowered output, which is fine because the source code references `asset("./logo.png")` and the hash never appears in user-facing files.

The decision between SHA-256, BLAKE3, and the like is settled toward **BLAKE3** (faster, ~5× SHA-256 on modern x86, no security regression). The truncation to 128 bits is the conservative point — 128 bits over a project's lifetime of at-most ~10^6 assets is collision-free at well below cosmic-ray-flips-RAM probability. If a project somehow accumulates 2^32 assets we'd revisit; for now 16 hex chars is the sweet spot of "short enough to read in error messages, long enough to never collide."

## The visitor's recognition shape

The visitor matches:

```
CallExpression {
  callee: Identifier("asset"),
  arguments: [StringLiteral(path)],
}
```

Deliberately rejected:

- **Template literals.** `asset(`./logo-${kind}.png`)` is rejected because we can't know the path at build time. The error message: "asset() requires a literal string path; use a lookup table for dynamic asset selection."
- **Identifier-bound paths.** `const p = "./logo.png"; asset(p)` is rejected because the path isn't visible to the visitor without expensive constant folding. Same error message.
- **`as const` arrays.** `asset(["./a.png", "./b.png"][0])` is rejected for the same reason.
- **Computed properties.** `asset(opts["icon"])` is rejected.

The reason is the same in every case: the build needs the path to be a literal so it can stat, hash, and bundle the file. A dynamic path means the build can't decide what to ship. If the developer wants dynamic asset selection, they write a small lookup table:

```tsx
const icons = {
  logo: asset("./logo.png"),
  brand: asset("./brand.png"),
};
const handle = icons[kind];
```

Each `asset()` call in the table is a literal; the lookup is dynamic. The build sees both literals and bundles both. The runtime selects between them. This is a feature, not a workaround — the user's intent (these N assets might be needed; ship all of them) is expressed precisely in the source.

## MIME sniffing

The host renders a fixed set of formats. The sniff reads the first 16 bytes of the file and matches against a small magic-number table:

```
89 50 4E 47          → image/png
FF D8 FF             → image/jpeg
47 49 46 38          → image/gif
52 49 46 46 ?? ?? ?? ?? 57 45 42 50  → image/webp
3C 73 76 67 / 3C 3F 78 6D 6C         → image/svg+xml
00 01 00 00          → font/ttf
4F 54 54 4F          → font/otf
77 4F 46 32          → font/woff2
```

The extension is consulted only as a hint. A `.png` file whose bytes start with the JPEG magic produces the JPEG entry — this catches the case where a developer renamed a file without converting it. We don't trust extensions because Carbon apps sometimes vendor third-party assets without canonical extensions (an SVG checked in as `.svg.txt`, a font with no extension at all from a font-foundry archive).

If the sniff matches none of the supported magics, the build emits `AST003` with a clear error: "asset() sniffed format `<unknown>` for `./vendored.dat`; supported formats are PNG, JPEG, GIF, WebP, SVG, TTF, OTF, WOFF2. To accept additional formats, add `[assets] extra_extensions = [\"dat\"]` to carbon.toml." The opt-in path exists for projects that need to bundle arbitrary opaque blobs (a binary database snapshot, a custom shader format) as long as the developer takes responsibility for the runtime side.

The MIME type is recorded in the manifest. The runtime uses it to decide which decoder to invoke (PNG via the kernel's image plugin, font via the text plugin, etc.). Without an accurate MIME, the runtime would have to guess, which produces user-visible bugs (the splash logo renders as garbage).

## The size cap

The cap is **16 MB** per asset. This is the cutoff `carbon-ideas/DSL/docs/06-asset-pipeline.md` settled on as a conservative threshold below which "synchronous read in the visitor" doesn't visibly slow the build. Most bundle assets are well under 1 MB; the 16 MB cap exists to catch accidentally-huge imports — the developer who tries to `asset("./training-data.json")` on a 200 MB JSON dataset.

The cap is enforced at stat time, before the read. If `fs.statSync` reports a size > 16 MB, the build emits a structured error:

```
error[AST004]: asset() refused to bundle a 234 MB file

  src/screens/Dashboard.tsx:42:18
  42 |   const data = asset("./training-data.json");
                        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

  Asset size: 234.7 MB
  Limit:      16.0 MB

help: For large bundled blobs, use a runtime resource handle:
        const data = await fetchResource("training-data.json");
help: Or split into smaller chunks and asset() each separately.
help: To override the cap (not recommended), set [assets] max_size_mb in carbon.toml.
```

The override exists for projects that genuinely need it (a graphics-heavy app vendoring a 200 MB texture atlas). We make it possible because forbidding it entirely is paternalistic; we make it loud because the typical case is a mistake.

The cap is enforced per-asset, not per-bundle. A project with 500 small assets totaling 200 MB is fine. A project with one 200 MB asset is rejected unless overridden.

## Bundle layout

`carbon build` produces:

```
dist/
├── bundle.qbc.zst         # the main bundle (bytecode + LZ4)
├── bundle.qbc.zst.map     # composed sourcemap
├── carbon.permissions.lock
├── .assets.json           # the manifest
└── assets/
    ├── a3f9c1b2d4e5f607.png
    ├── 9b1e8c0f7d6a4321.woff2
    └── ...
```

The manifest:

```json
{
  "version": 1,
  "entries": {
    "a3f9c1b2d4e5f607": {
      "path": "assets/a3f9c1b2d4e5f607.png",
      "size": 4823,
      "mime": "image/png",
      "originalPath": "src/components/logo.png"
    },
    "9b1e8c0f7d6a4321": {
      "path": "assets/9b1e8c0f7d6a4321.woff2",
      "size": 38912,
      "mime": "font/woff2",
      "originalPath": "src/fonts/Inter-Variable.woff2"
    }
  }
}
```

The `originalPath` is for diagnostics — error messages that mention an asset hash can also mention the originating source file. It's not a security concern (the manifest doesn't ship to end-users; only the bytes do) and not load-bearing for the runtime.

The CLI's `bundle` step (`01-cli/build-pipeline-integration.md`) takes `dist/` and either ships it as-is (the dev case, where `dist/dev.qbc.zst` is what the kernel mmaps) or packs it into a single platform installer (the release case, where the bundle, manifest, and asset directory are concatenated into a tar-like flat archive embedded in the platform binary). The latter is `09-distribution-and-updater/`'s territory; the asset pipeline produces the same `dist/` shape either way.

## Runtime resolution

```ts
function __asset(hash: string): AssetHandle {
  return resolveAsset(hash);
}
```

`resolveAsset` is provided by `@carbon/runtime` and:

1. Looks the hash up in the bundle's manifest (loaded into memory at kernel startup; manifest is small, ~100 bytes per entry).
2. Returns an `AssetHandle` (a small struct: `{ id: number; mime: string }`) the kernel can render via `<Image src={handle}>` or the equivalent plugin call.
3. On first reference to a given hash, the kernel `mmap`s the asset's region from the bundle. Subsequent references reuse the mapped region.
4. Throws `UnknownAssetHash` if the hash is not in the manifest. This can only happen if the bundle was corrupted or hand-edited — the build guaranteed every emitted hash has a corresponding entry.

The runtime never reads the asset bytes synchronously into JS heap. The bytes stay mapped; the kernel's image plugin (or font plugin, or whatever the MIME calls for) decodes from the mapped region directly. This is the "no base64, no fetch" guarantee the source material (`carbon-ideas/DSL/docs/06-asset-pipeline.md§Goals`) commits to.

## How the cache integrates

The build cache (`build-cache.md`) stores per-file DSL-pass output keyed by content + plugin version + spec version + options. The asset pipeline's per-file work is part of that output; the cached metadata block carries the asset hashes a file referenced:

```
metadata: {
  ...
  assets: ["a3f9c1b2d4e5f607", "9b1e8c0f7d6a4321"],
}
```

When a `.png` file changes (the *asset*, not the source file referencing it), the cache machinery has to invalidate every importer of that asset. This is where the asset pipeline crosses the cache boundary.

The mechanism: the incremental graph (`incremental-graph.md`) treats `asset(...)` calls as DSL-specific edges from the source module to the asset file. When the file watcher reports a change to `logo.png`:

1. The pipeline computes the new hash of `logo.png`.
2. If the new hash differs from the recorded one, every module whose `metadata.assets` contains the old hash is dirty.
3. Those modules are re-DSL-passed (cache miss because the lowered `__asset("...")` call now contains a new string).
4. The bundler re-emits the bundle with the new asset entry; the asset directory updates.

The detail that makes this work is that the per-file cache entry's metadata records *which* asset hashes the file consumed. Without that record, an asset change would either invalidate everything (correct but slow) or invalidate nothing (fast but wrong). With it, an asset change invalidates exactly the importers that referenced it.

A subtlety: the cache key for a source file does **not** include the asset's content. The source file's cache entry is keyed only by the source bytes, plugin versions, etc. Two builds of the same source file at different times — one with `logo.png` at hash A, one with `logo.png` at hash B — produce different cache values (the `__asset("...")` literal differs) under the same key. Reusing the cache value across the change would produce stale output.

We avoid this by including a **resolved-asset-hashes hash** in the cache key — a BLAKE3 over the sorted list of `(path, content_hash)` pairs the file consumed during the last build. When a referenced asset changes, the cache key changes; a fresh DSL pass runs. This is the cheapest correct way to handle the dependency.

## Two assets, same content

Two `asset()` calls in two different source files referencing two different paths to the same file content produce one bundle entry. The asset table is keyed by hash, not by path; deduplication happens automatically. The two source files each have their own cache entry, but both entries reference the same `__asset("...")` hash, and the bundle's `dist/assets/` directory has one file.

If a user copies `logo.png` to `logo-copy.png` and references both, the bundle entry deduplicates. The cost is one extra `stat` and one extra hash computation; the win is no wasted bytes. The build emits a structured info-level message ("logo-copy.png and logo.png have identical content; deduplicated to one bundle entry") which the dev-mode banner shows briefly.

## Two source files, same asset path

Two source files each calling `asset("./logo.png")` from different directories — `./src/header/logo.png` and `./src/footer/logo.png` — are different assets if the bytes differ, same asset if the bytes match. The MIME-sniff and hash machinery handles both cases identically; the path is only used to locate the file, not to identify it.

## Reload behaviour in `dev`

In `carbon dev`, asset files are watched (`01-cli/dev-loop.md`) alongside source files. On change:

1. Watcher fires for `./src/components/logo.png`.
2. Pipeline re-stats, re-hashes the file. If the hash didn't change (`mtime` lies, common cases), skip.
3. If the hash changed: invalidate importers per the cache rule above. Re-bundle the asset entry. Push an `asset-replaced` event over the dev channel to the running kernel.
4. The kernel's runtime swaps the asset content under the existing `AssetHandle.id`. The handle's identity stays stable so existing references don't break — `<Image src={logo}>` keeps showing the same `logo` reference, but the underlying bytes change. The kernel re-decodes and the next render paints the new image.

This is the asset-side equivalent of reactive HMR (`reactive-hmr.md`): the running app's state survives the swap. In particular, the user's scroll position, expanded panels, and form contents stay; only the visible image changes.

## Failure modes

- **Asset disappears mid-build.** A user deletes `logo.png` while the build is running. `fs.statSync` succeeds at the start, the read fails partway. The pipeline catches the I/O error, emits `AST005` ("asset deleted during build"), aborts the build. The user re-runs after restoring or removing the reference.
- **Asset is a symlink to outside the project root.** Allowed if the symlink target is readable and the resolved bytes can be hashed. Recorded in the manifest by content hash, not by symlink path. A symlink whose target moves between builds is treated as a content change.
- **Asset is on a network filesystem.** Works but slow. Print a warning when first detected. Recommend local storage.
- **Asset is binary-identical to a previous build but on a different path.** Deduplicated; one bundle entry. The "originalPath" in the manifest reflects whichever path won the deduplication race (deterministic by source order; documented as such to avoid CI flakes).
- **Asset's MIME sniff conflicts with extension.** Trust the sniff. Log a warning ("expected PNG, sniffed JPEG; renaming to .jpg in the manifest"). The user's source code still has `asset("./logo.png")`; the bundle has `assets/<hash>.jpeg`. This is a quiet-but-visible nudge to fix the extension.
- **Asset is empty (0 bytes).** Rejected with `AST006`. A 0-byte asset is almost certainly a mistake (failed copy, truncated download).

## Cross-platform path normalisation

A `asset("./logo.png")` call written on Windows resolves the same way as the same call on Linux: paths normalised to forward slashes, case-insensitive on case-insensitive filesystems, content-hashed before any path-based comparison. The manifest's `originalPath` is forward-slash normalised so a build on Windows produces a manifest byte-identical to a build on Linux from the same source. This is required for the determinism guardrail (G-build-6) and for reproducible CI.

## Realistic numbers

Per-asset cost during a cold build:

| Phase | Cost (1 KB asset) | Cost (1 MB asset) |
|---|---|---|
| `fs.statSync` | ~50 µs | ~50 µs |
| Read | ~100 µs | ~3 ms |
| BLAKE3 hash | ~5 µs | ~300 µs |
| MIME sniff | ~1 µs | ~1 µs |
| Write to bundle dir | ~200 µs | ~3 ms |
| **Total per asset** | **~400 µs** | **~6 ms** |

A typical project has ~50–200 assets. Total asset-pipeline time for cold build: ~20–500 ms, dominated by I/O on the larger assets. On warm rebuilds (cache hits on every asset), the cost drops to ~50 µs/asset for the stat-and-compare-hash check.

The pipeline is parallelised across the worker pool (`incremental-graph.md`); all asset hashing happens concurrently with source-file DSL passing. On 8 cores, 200 assets at ~400 µs each is ~10 ms of wall time, dwarfed by the bundler step.

## Cross-references

- `01-cli/build-pipeline-integration.md` — the CLI's role in producing `dist/` with `bundle.qbc.zst`, `.assets.json`, and the `assets/` directory.
- `06-dsl/asset-function.md` — the DSL-side semantic decisions about `asset()` recognition and what other shapes the visitor accepts (or doesn't).
- `build-cache.md` — the per-file metadata that records asset dependencies for invalidation.
- `incremental-graph.md` — the dependency graph that propagates asset-change invalidation to importers.

## What ships when

- **v0.5**: visitor recognition, BLAKE3 hashing, manifest emission, basic deduplication. The asset pipeline is the smallest-scope feature in this epic and ships first because the implementation is largely done in the existing `babel-plugin-dsl` (with SHA-256; we swap to BLAKE3 and add the size cap).
- **v0.5**: 16 MB cap with structured error.
- **v1.0**: dev-mode hot-swap with stable handle identity. Reload preserves UI state across asset edits.
- **v1.0**: cross-platform manifest determinism (forward-slash paths, deterministic ordering).
- **v1.x**: pre-decoded texture cache for known-eager assets (`carbon-ideas/features/architecture/18-asset-pipeline.md§D-173`'s "pre-baked textures in bundle"). This is an opt-in optimisation — annotate an asset for eager pre-decode, the pipeline emits a decoded GPU-friendly form alongside the original bytes.
- **v1.x**: `extra_extensions` opt-in for vendor-format blobs.

## What carbon-native specifically gets out of this

The user-facing pitch: a typo in an asset path is a build error pointing at the source line, not a runtime failure that ships to production. A renamed asset doesn't invalidate the cache. An asset used in two screens has one entry in the bundle. An accidentally-huge asset is caught at build time with a clear remediation. The same image always has the same hash, so deploys diff cleanly across releases.

Compare to the alternatives:

- **Webpack's loaders + content hashing**: similar shape; heavier to configure; no compile-time existence check (path errors fail at runtime).
- **Vite's `import asset from './logo.png'`**: similar shape; ESM-style; doesn't deduplicate across import paths; no compile-time existence check (it's a glob-resolved import).
- **Tauri's resource handle**: runtime path-based; no compile-time existence check; no deduplication.
- **Manual fetch + base64**: no.

Carbon's `asset()` is the smallest, fastest, most-correct version of this pattern in the framework space. It costs us a tiny visitor and a manifest emitter; it buys the developer the entire static-asset story without any further configuration.

## Open sub-questions

1. **Should we hash entire-asset content or only a stable subset for image formats?** A PNG with the same image content but different metadata (timestamp in the IDAT chunk, gAMA chunk) hashes differently. For caching purposes, hashing only the pixel data would dedupe across re-encodings. Trade-off: more complex hash, possibly insecure (deliberately-poisoned metadata could collide on pixel-only hash). Skip; full-content hash is simpler and right.
2. **Do we ship a `carbon optimize-assets` subcommand?** Run `pngquant`, `oxipng`, `cwebp` on bundle assets to shrink them. Useful but separable; lives in CLI scope, not pipeline. Defer.
3. **Asset pipeline for non-bundled resources.** Some assets (a 200 MB game world, user-generated content) shouldn't be in the bundle but should still benefit from the same hash-addressing. A `resource("./worlds/level-3.dat")` shape that emits a runtime fetch handle. Out of scope for v1; revisit if game-engine-shaped use cases land.
4. **Sub-asset addressing.** A spritesheet PNG referenced via `asset("./sprites.png", { rect: [0, 0, 32, 32] })` to extract a specific sub-rectangle. Useful but adds visitor complexity and a runtime dependency on image cropping. Defer; a runtime API on top of `asset()` is enough.
5. **Asset dependencies between assets.** A CSS file that references `url(./logo.png)` would need the visitor to walk the CSS and recursively asset() each url. We don't have CSS-at-runtime today (no DOM); when a CSS plugin lands, this is its problem. Out of scope here.

These don't block v0.5. The pipeline is small, well-understood, and largely already implemented; the work in this brief is to harden the existing visitor, swap SHA-256 for BLAKE3, add the size cap, integrate with the cache's metadata block, and write the property tests for hash determinism and dedup.

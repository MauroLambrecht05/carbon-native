# Asset Pipeline

`asset("./logo.png")` looks like a humble call. Behind it sits the
build-time asset graph that decides what ships in the bundle, how it's
addressed, and how the runtime resolves a hash back to a renderable
handle.

## Goals

1. **Compile-time existence check.** A typo in a path fails the build.
2. **Content-addressed bundle.** Two `asset("./logo.png")` calls in
   different files dedupe to one bundle entry.
3. **Bundle-stable handles.** A re-build that doesn't change the file
   keeps the same hash, enabling cheap diff-deploys.
4. **No base64 / no fetch.** The host resolves the hash directly to a
   memory-mapped region.

## Recognition

The visitor matches:

```
CallExpression {
  callee: Identifier("asset"),
  arguments: [StringLiteral(path)],
}
```

We deliberately do not accept template literals, `as const` arrays, or
identifier-bound paths. The path must be a literal so we can resolve it
at build time. If the user wants dynamic asset selection, they
`asset("./img/a.png")`, `asset("./img/b.png")` and pick at runtime.

## Resolution

Given a call site at `<project>/src/components/Card.tsx`:

```ts
asset("./logo.png")
```

Resolution:

1. Compute the absolute path: `<project>/src/components/logo.png`.
2. `fs.statSync` — if missing, emit `AST001` with a code-frame error.
3. Reject paths that escape the project root (`AST002`). The project
   root is the directory containing `carbon.config.ts`.
4. Read the file (sync; assets are typically small) and hash with
   BLAKE3-128, hex-truncated to 16 chars. We chose BLAKE3 over SHA-256
   for speed; truncating to 128 bits gives us collision resistance
   well beyond what the bundle needs.

The hash + metadata is recorded in `BuildContext.assets`:

```ts
interface AssetEntry {
  hash: string;       // 16 hex chars
  abspath: string;
  size: number;
  mime: string;       // sniffed; falls back to ext-based guess
  importedFrom: Set<string>; // for diagnostics
}
```

## MIME sniffing

The host renders `.png`, `.jpg`, `.jpeg`, `.gif`, `.webp`, `.svg`,
`.ttf`, `.otf`, `.woff2`. Other extensions are accepted only if the
user passes `assetExt: [...]` in plugin opts; otherwise `AST003`.

Sniffing reads the first 16 bytes of the file. We don't trust the
extension because Carbon apps sometimes vendor third-party assets
without canonical extensions. The sniff uses a small magic-number
table:

```
89 50 4E 47        → image/png
FF D8 FF           → image/jpeg
47 49 46 38        → image/gif
52 49 46 46 ?? ?? ?? ?? 57 45 42 50  → image/webp
3C 73 76 67 / 3C 3F 78 6D 6C         → image/svg+xml
00 01 00 00        → font/ttf
4F 54 54 4F        → font/otf
77 4F 46 32        → font/woff2
```

## Lowering

```tsx
const logo = asset("./logo.png");
```

becomes:

```ts
import { __asset } from "@carbon/dsl-runtime";
const logo = __asset("a3f9c1b2d4e5f607");
```

The hash is the only thing in the lowered code; the path is gone.

## Bundle layout

`carbon build` produces:

```
dist/
  app.js
  app.js.map
  .permissions.json
  .assets.json
  assets/
    a3f9c1b2d4e5f607.png
    9b1e8c0f7d6a4321.woff2
    ...
```

`.assets.json` is the manifest the CLI consumes:

```json
{
  "version": 1,
  "entries": {
    "a3f9c1b2d4e5f607": {
      "path": "assets/a3f9c1b2d4e5f607.png",
      "size": 4823,
      "mime": "image/png",
      "originalPath": "src/components/logo.png"
    }
  }
}
```

The host's bundler concatenates `app.js`, the manifest, and the asset
files into a single `app.carbon` (a tar-like flat archive) for
distribution. The host loads the manifest at startup and `mmap`s each
asset on first reference.

## Runtime resolution

```ts
function __asset(hash: string): AssetHandle {
  return resolveAsset(hash);
}
```

`resolveAsset` is provided by `@carbon/runtime` and:

1. Looks the hash up in the bundle manifest.
2. Returns an `AssetHandle` (a small struct: `{ id: number; mime: string }`)
   the engine can render via `<Image src={handle}>` or the `image()`
   draw op.
3. Throws if the hash is unknown — but this can only happen if the
   bundle was corrupted, since the build guaranteed the entry exists.

## Reload behaviour

In `carbon dev`:

- Watching the asset file, on change re-hash and re-emit.
- The dev server pushes an `asset-replaced` event over the dev
  channel; the runtime swaps the live `AssetHandle` content
  in-place. The handle identity (the `id`) stays the same so existing
  references don't break.

## Why content-hashing rather than path-based ids?

Three reasons:

1. **Caching.** A non-changed asset between builds keeps the same
   hash, so deploy diffs are minimal.
2. **Refactor-safe.** Renaming `logo.png` to `brand.png` doesn't
   invalidate a cached bundle entry if the bytes are unchanged.
3. **Dedup.** Two files with the same content get one bundle entry.

The cost is that the source code references opaque hashes, which is
fine because the source code references `asset("./logo.png")` and the
hash never appears in user-facing files.

## Known limitations

- **Dynamic asset paths.** Not supported. Use a small lookup table
  (`{ logo: asset("./logo.png"), icon: asset("./icon.png") }`).
- **Extremely large assets.** The synchronous read in the visitor
  blocks Babel; for assets > 16 MB we switch to async resolution and
  the visitor returns a placeholder hash that the post-pass fills in.
  The cutoff is conservative; most bundle assets are < 1 MB.
- **Cross-platform paths.** We always normalise to `/`-separated paths
  before hashing the manifest entry. Windows-vs-POSIX path
  differences don't affect the hash (which is content-only) so the
  manifest is reproducible across platforms.

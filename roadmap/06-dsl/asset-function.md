# `asset()` — compile-time content-addressed asset resolution

`asset("./logo.png")` is the construct most clearly worth keeping. It rides on a syntax shape TypeScript already accepts (a function call with a string-literal argument), it solves a real problem (asset paths drifting between code and bundle), and it costs almost nothing to maintain. In every flavour of the decision in `keep-subset-or-kill.md` it survives — the only question in Option C (kill the DSL entirely) is whether it survives as a *compile-time* helper or as a *runtime* helper, and the answer to that has implications worth pulling out.

This file describes what `asset()` does, why it earns its weight, what the implementation looks like, and what trade-offs come with the build-time-vs-runtime split.

## What it does

A call to `asset(<string-literal-path>)` is recognised by the Babel visitor in `carbon-ideas/DSL/babel-plugin/src/visitors/asset-call.ts`. The visitor:

1. resolves the path relative to the source file's directory;
2. statSyncs the file (compile error if missing — `AST001`);
3. rejects paths that escape the project root (`AST002`);
4. reads the file and hashes it with BLAKE3-128, hex-truncated to 16 chars;
5. records the entry into a per-build asset graph (`BuildContext.assets`);
6. rewrites the call site to `__asset("a3f9c1b2d4e5f607")`.

At runtime, `__asset(hash)` looks the hash up in the bundle's asset manifest, mmap's the asset bytes on first reference, and returns an opaque `AssetHandle` with an `id` and a `mime` field. The kernel renders that handle via `<Image src={handle}>` or via the `image()` op inside a draw block.

The bundle layout, from `carbon-ideas/DSL/docs/06-asset-pipeline.md`:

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

`.assets.json` carries the manifest the host loads at startup:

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

The host's bundler concatenates `app.js`, the manifest, and the asset files into a single `app.carbon` (a tar-like flat archive) for distribution.

## Why it earns its weight

Three properties make `asset()` a clear keep.

**Compile-time existence.** `asset("./logo.png")` fails the build if the file isn't there. `asset("./loog.png")` (typo) fails the build with a code-frame error pointing at the typo. The runtime equivalent — calling `loadAsset("./logo.png")` and getting a runtime exception — defers the same error to the user's machine. The build-time check is strictly better.

**Content-addressed deduplication.** Two `asset("./logo.png")` calls in different files dedupe to one bundle entry because the hash is content-derived. A monorepo with a shared design-system that gets imported into three apps doesn't ship the same icon three times. A user-side `loadAsset("./logo.png")` call in two places ships the file twice unless the bundler does the dedup separately, which is more bundler complexity to maintain.

**Bundle-stable handles.** A re-build that doesn't change the file keeps the same hash, which means cheap diff-deploys: the differential updater (`09-distribution-and-updater/`) sees only the changed assets in the manifest. A path-based naming scheme would invalidate every cached entry on rename. The hash-based naming makes refactor (rename `logo.png` to `brand.png`) free at the deploy layer.

These three together are the reasons every static-asset toolchain that takes itself seriously (Webpack's `file-loader`, Vite's asset pipeline, esbuild's loader plugins, Next.js's `import logo from './logo.png'`) ends up with content-hashing. `asset("./logo.png")` is the carbon-native version of the same idea.

## Why it ships as a function call, not a keyword

The shape `asset("./logo.png")` is already valid TypeScript: it's a function call with a string-literal argument. TypeScript's parser reads it. The IDE understands it. Go-to-definition on `asset` resolves to the runtime helper's import. ESLint runs normally. Prettier formats it normally.

Compare to a hypothetical `asset ./logo.png` keyword form: that requires a parser extension or a textual preprocessor. It buys nothing — the call-shape reads almost identically, plus has the property that it can't accidentally be invoked with non-literal arguments because the visitor enforces literal-only at build time. The `asset` identifier itself is just an import; if a user wants to shadow it with their own `asset` binding in scope, the visitor steps aside (the binding-check in `asset-call.ts` does exactly this).

This is why `asset()` survives even in Option B (subset to five) without controversy: there's no preprocessor cost, no novel syntax, and the analysis is the entire value.

## Resolution algorithm

For a call site at `<project>/src/components/Card.tsx`:

1. Compute the absolute path: `<project>/src/components/logo.png`.
2. `fs.statSync` — if missing, emit `AST001` with a code-frame error.
3. Reject paths that escape the project root (`AST002`). The project root is the directory containing `carbon.config.ts`.
4. Read the file (sync; assets are typically small) and hash with BLAKE3-128, hex-truncated to 16 chars. BLAKE3 over SHA-256 for speed; 128 bits is plenty for collision resistance at the bundle scale we'll ever reach.

The synchronous read is a deliberate trade-off. Babel visitors run sync, and most assets are under a megabyte. For unusually large assets (>16 MB, per the spec), the visitor returns a placeholder hash and the post-pass fills it in from an async resolver. The cutoff is conservative; the median bundle asset is ~5 KB.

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

`importedFrom` is the set of source files that referenced this hash. It's used for `did you mean` diagnostics ("the asset `9b1e8c0f` is referenced from `src/A.tsx` and `src/B.tsx`; if you renamed `logo.png` to `brand.png`, you might have missed the second site") and for the rebuild-on-asset-change logic in `carbon dev`.

## MIME sniffing

The host renders `.png`, `.jpg`, `.jpeg`, `.gif`, `.webp`, `.svg`, `.ttf`, `.otf`, `.woff2` natively. Other extensions are accepted only if the user passes `assetExt: [...]` in plugin options; otherwise `AST003`.

Sniffing reads the first 16 bytes and matches a small magic-number table:

```
89 50 4E 47        → image/png
FF D8 FF           → image/jpeg
47 49 46 38        → image/gif
52 49 46 46 ... 57 45 42 50  → image/webp
3C 73 76 67 / 3C 3F 78 6D 6C → image/svg+xml
00 01 00 00        → font/ttf
4F 54 54 4F        → font/otf
77 4F 46 32        → font/woff2
```

Extensions are not trusted because carbon apps sometimes vendor third-party assets without canonical names. The sniff is the source of truth; the original extension is preserved in `originalPath` for the manifest's audit trail but isn't used for routing.

## Reload behaviour in dev

In `carbon dev`, the build watcher tracks every file referenced via `asset()`. On change:

1. The asset is re-hashed.
2. If the hash is unchanged, nothing happens (the contents matched the cache).
3. If the hash changed, the dev server pushes an `asset-replaced` event over the dev channel. The runtime swaps the live `AssetHandle` content in-place, keeping the handle's identity stable so existing references don't break.

This is why the runtime returns an `AssetHandle` (an opaque ID) rather than a raw bytes-buffer or a URL: the handle's identity is stable across reloads even when its contents change. JSX trees that hold a reference to the handle don't need to re-render on hot-reload of the asset.

## Why content-hashing rather than path-based ids

Three reasons, each load-bearing:

- **Caching.** A non-changed asset between builds keeps the same hash, so deploy diffs are minimal. The differential updater in `09-distribution-and-updater/` uploads only changed entries; without content-hashing every rebuild ships every asset.
- **Refactor-safe.** Renaming `logo.png` to `brand.png` doesn't invalidate a cached bundle entry if the bytes are unchanged. Refactors are free at the deploy layer.
- **Dedup.** Two files with the same content get one bundle entry. This matters for fonts (the same Inter weight referenced from a design-system package and the app), for icons (the same SVG re-vendored across components), and for build artifacts (multiple components compiled with the same image asset).

The cost is that the source code references opaque hashes after lowering, which is fine because the source code references `asset("./logo.png")` and the hash never appears in user-facing files. The lowered output is for the runtime, not the developer.

## What survives in each DSL choice

In Option A (keep all eight), `asset()` ships exactly as specified.

In Option B (subset to five), `asset()` ships exactly as specified. No change.

In Option C (kill entirely), `asset()` either ships as a *runtime* helper (the function reads the file at runtime, hashes it, looks it up in the manifest) or doesn't ship at all. Both are worse than the build-time version:

- Runtime hashing: the build still has to know about every asset to bundle it, so the build-time analysis has to happen *somewhere* — either as an explicit `assets` field in `carbon.toml` (the developer hand-maintains it) or as a separate "scan source for asset paths" pass that recovers what `asset()` does today via a regex over `.tsx` files. Both reintroduce the drift problem `asset()` solved.
- No `asset()`: assets are managed by the developer, who copies them into a `public/` directory and references them by relative URL. The runtime helper resolves the URL against the bundle. This is the Vite shape. It works, but it loses the dedup, the bundle-stable handles, and the compile-time existence check.

The takeaway: `asset()` is one of the cheap wins of having a DSL at all. The visitor is small, the diagnostics are clean, the value is concrete. Keeping it is right in any subset; killing it is the cost of going to Option C.

## Diagnostics

Three error codes:

- **AST001** — "asset `./looo.png` not found" with a code-frame pointing at the call site. The most common case; should suggest the closest match in the project tree if the edit distance is small. Today's reference implementation has the suggester wired to the file-system walk.
- **AST002** — "asset path `../../../etc/passwd` is outside the project root." The project root is the directory containing `carbon.config.ts`. Prevents accidental (or intentional) escape via relative paths.
- **AST003** — "asset `./data.bin` is not a renderable type" with the sniffed magic if any. Comes with a suggestion to add `assetExt: [".bin"]` to plugin options if the user wants opt-in support.

There is one subtlety. The `asset()` call requires a *literal* path, not a template literal or a variable. The diagnostic for `asset(name)` (where `name` is a variable) is a fourth case the visitor handles by reporting "asset() requires a string literal path; use a lookup table for dynamic selection." Users build the lookup pattern explicitly:

```ts
const icons = {
  logo: asset("./logo.png"),
  brand: asset("./brand.png"),
};
```

This is a deliberate restriction. Allowing dynamic paths would defeat compile-time validation and dedup.

## Comparables

**Vite's `import logo from './logo.png'`.** Same compile-time resolution. Hash-based naming. Dedup. The standard pattern in the Vite ecosystem. Differs from `asset()` in that it goes through the import system (which means the bundler has to recognise binary imports as a special case) instead of through a function call (which the bundler treats as opaque).

**Webpack's `file-loader` and `asset/resource` modules.** Same idea: hash-named output files, manifest mapping. More mature, more configurable, much heavier in build-pipeline complexity.

**Next.js's `next/image` with `import logo from './logo.png'`.** Compile-time resolution + deferred loading + blurhash placeholder generation. Heavier than `asset()` because it also generates LQIP previews; but the resolution shape is identical.

**Bun's `Bun.file('./logo.png')`.** Runtime helper. No content addressing. Reads the file at runtime. Closer to what Option C ships if `asset()` is dropped.

**Tauri's `tauri::AssetResolver`.** Runtime resolver against an `assets/` folder bundled at build time. The bundling is build-time; the resolution is runtime. Closer to Option C.

The pattern: build-time content addressing is the standard answer in the Webpack/Vite ecosystem; runtime resolvers are the Tauri/Bun/Electron answer. Carbon-native gets to pick. The visitor approach is the Vite-shaped answer wrapped in a function-call shape instead of an import shape, which is fine because TypeScript imports of binary files are a Vite-specific extension and we don't have to re-create that magic.

## Performance

Build-time: synchronous file reads dominate, but they're cached on a per-file mtime basis so subsequent builds reuse hashes. A 200-asset project costs around 20 ms cold and ~0 ms warm (cache hits). BLAKE3 hashing is around 1 GB/s on a modern laptop, so even multi-megabyte assets are below the noise floor.

Runtime: the host loads the manifest at startup (a small JSON file, parsed once). First reference to an asset mmaps its file (around 10 microseconds for the syscall). Subsequent references reuse the mmapped region (~0 ns). The `AssetHandle` is a 16-byte struct passed around by value. None of this shows up on profiles.

## Cross-platform paths

Windows-vs-POSIX path differences are normalised before hashing. The hash is content-only, so paths don't affect it. The manifest's `originalPath` field is normalised to forward slashes for reproducibility across platforms — a bundle built on Windows and a bundle built on macOS produce byte-identical manifests if the asset contents are identical.

This matters for the `09-distribution-and-updater/` differential updater: a developer building on Windows for distribution to macOS users wants the manifest hashes to be stable across the two host platforms. Path normalisation handles that.

## Open sub-questions

1. **Should `asset()` accept directory references?** `asset("./icons/")` could expand to a directory of hashed entries. Useful for icon sets. Today the visitor only accepts file paths. Default: file-only for v1; directory-asset is a v2 idea.
2. **Should asset hashes be content-stable across asset-format conversions?** A PNG-to-WebP conversion at build time changes the bytes and thus the hash. Today this is treated as "different asset"; an alternative is to hash the *source* file and store the converted output under that hash. The latter is more deploy-stable but requires the asset graph to know about format conversions. Default: hash the bytes that ship.
3. **What's the size limit?** Today >16 MB switches to async resolution. Should the limit be configurable? Probably yes, via `dsl.assetSizeLimit` config. Most apps will never hit it.
4. **Should `asset()` support remote URLs?** `asset("https://cdn.example.com/logo.png")` could fetch and bundle at build time. Useful for design-system distribution. Today the visitor rejects non-relative paths. Default: local-only; remote URLs are a different feature.
5. **Should there be a `assetUrl()` variant that returns a string URL instead of an `AssetHandle`?** Useful for pass-through to plugins that take URLs (like `<a href="...">`). Today every asset is a handle; URL-string would be a thin runtime wrapper. Probably yes, in a v1.1.

These can wait. The construct as specified ships in any DSL choice.

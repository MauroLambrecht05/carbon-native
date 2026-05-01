# Extract image decoders from the kernel into `carbon-image`

Image format decoders — PNG, JPEG, WebP, GIF, BMP, etc. — are currently statically linked into the kernel through the `image` crate and its format-specific dependencies. This contributes about 0.8 MB to the kernel binary. As with audio and wgpu, the right home for image decoders is a plugin: apps that don't render images don't pay the cost.

This is structurally the simplest of the three extractions. The image-decoding work is purely byte-in / pixmap-out — no per-frame callbacks, no realtime threading, no GPU lifecycle. The plugin produces a decoded RGBA buffer, the kernel composites it into the paint surface as part of normal layout/paint.

## What gets moved

Out of the kernel:

- The `image` crate dependency.
- Format-specific decoder dependencies (libpng, libjpeg-turbo via `jpeg-decoder`, etc.).
- The decode-on-demand glue currently sitting next to the asset loader.
- EXIF parsing if any (it's a security-relevant codepath; the strip-on-decode behaviour moves with it).

What stays in the kernel: the asset loader itself (which knows about `mmap`'d asset bundles, content-addressed lookup, and so on) and the JSX `<Image>` intrinsic. When the kernel encounters an image asset, it calls the image plugin's decoder and gets back an RGBA buffer.

## The `carbon-image` plugin

Already exists at `packages/carbon-image/`. Same situation as `carbon-audio` — a real plugin in flight, but the kernel still has it as a path-dep. The extraction is mostly removing the static link.

Default decoders shipped:

- PNG (essential).
- JPEG (essential).
- WebP (modern web; small added cost via libwebp).
- GIF (animated GIFs are useful; ~30 KB added).
- BMP (small, not load-bearing but cheap).

Skipped by default (per `00-the-frame/what-we-are.md`'s discipline of not bundling everything):

- AVIF (decoder is large — about 600 KB. Add as `carbon-image-avif` subplugin if demand appears.)
- HEIC (Apple-format, requires libheif — about 800 KB. Subplugin only.)
- TIFF (multi-layer, large surface. Subplugin only.)
- SVG (scale-independent, requires resvg/Cairo — multi-MB. Definitely a subplugin or even a separate plugin if needed.)

This subplugin pattern lets the default `carbon-image` stay small (~0.5 MB after extraction; the saved 0.3 MB vs the kernel's current bundle comes from dropping AVIF and TIFF) while letting apps that need exotic formats opt in.

## Memory model

The plugin's decoder produces an RGBA `Vec<u8>` (or equivalent). Cross-DLL allocation is a real concern: the plugin allocates the buffer in its own heap, the kernel composites from it, then the buffer is freed. The plugin ABI (`03-plugin-system/abi-design.md`) has `host_alloc` / `host_free` helpers for cross-DLL allocation: the plugin allocates via `host_alloc` (from the kernel's heap), the kernel can free it directly. This works without each side carrying its own Rust runtime.

A future optimization: avoid the copy entirely by streaming decoded rows into a kernel-allocated pixmap buffer. v1 ships the simple "plugin allocates, kernel composites, plugin frees" model.

## What about animated images?

Animated GIFs and animated WebPs work via repeated decode calls — the plugin returns frame N's pixmap, the kernel triggers a re-render at frame N+1's timestamp, the plugin returns the next pixmap. This is per-frame plugin work but it's not on the per-frame kernel paint path (the renderer just uses the most-recent pixmap). Latency is fine.

For more sophisticated animated-image use cases (10+ FPS animated WebP backgrounds, video-as-image), a future `carbon-video` plugin is the right home, not `carbon-image`.

## Effort estimate

Roughly the same as `carbon-audio`:

- Remove the `image` path-dep from the kernel: 1 day.
- Plugin-side: probably already done; verify `carbon_plugin_register` wires up the decoder; verify the JSX `<Image>` element calls into the plugin: 2–3 days.
- Demo apps (`image-viewer`): 1 day.
- CI / per-platform builds: 2–3 days.
- Document the subplugin pattern (`carbon-image-avif`, etc.): 2 days.

Total: 1–2 weeks.

## What changes for app authors

For apps that don't load images: nothing, save ~0.8 MB.

For apps that load images: declare `[plugins.carbon-image]`, use `<Image src="..." />` JSX as before. The first image decode triggers `dlopen` of the plugin (one-time ~3 ms cost). Subsequent decodes are near-zero overhead.

For apps that need AVIF/HEIC/TIFF/SVG: declare additional plugins (`carbon-image-avif`, etc.). These are user-managed.

## Open sub-questions

1. **Does the kernel bundle `<Image>` as a JSX intrinsic, or does the plugin own the JSX binding?** Probably the JSX intrinsic stays in the kernel (so apps without the plugin can still parse JSX containing `<Image>`, even though it won't render). When the plugin is missing, `<Image>` renders a placeholder (broken-image icon) rather than crashing. This matches how browsers handle missing images.
2. **Is image decoding ever per-frame work?** Static images: no, decoded once. Animated: yes, but the per-frame work is the *display* of an already-decoded frame; the *decoding* of the next frame can happen in advance on a worker thread. The plugin should pre-decode where possible.
3. **What about extremely large images (10000×10000+)?** Memory pressure; the decoder might want to decode in tiles. The current `image` crate doesn't tile by default. v1 ships full-decode-into-RAM with a 100 MB cap; tiled decode is a v1.1 if real apps hit the cap.
4. **EXIF stripping**: image plugin strips EXIF on decode by default (privacy concern; raw EXIF leaks GPS, camera, etc.). Apps that need EXIF can request it via a flag. Already aligned with `04-security-and-capabilities/`'s privacy discipline.

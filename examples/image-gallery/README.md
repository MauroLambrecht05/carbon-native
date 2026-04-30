# image-gallery

Click-through gallery demonstrating the `carbon-image` native plugin
(`__carbon_image_load_path`) and the `image.read` capability scope.
Five test fixtures (PNG + JPEG) ship in `assets/`. Click a thumbnail
to swap the main image; the metadata panel shows path, dimensions,
format, and the size of the decoded RGBA8 buffer.

This is the click-only counterpart to the existing `image-viewer`
example: same plugin path, but with a multi-image strip instead of a
two-button A/B switch. GPU texture upload to the rasterizer is still
pending (Phase 2 of the carbon-image work, see `IMAGE_IMPL.md`), so
the main image area renders a slate placeholder annotated with the
selected path while the metadata panel shows real decoded values.

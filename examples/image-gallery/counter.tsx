// image-gallery — click-through gallery demo for the carbon-image plugin.
//
// What's exercised here:
//   - __carbon_image_load_path host import (capability: image.read)
//   - PNG + JPEG decode through the native plugin
//   - Per-image metadata surfacing: width, height, format
//
// UI:
//   ┌──────────────────────────────────────────┐
//   │           ┌──────────────┐               │
//   │           │  main image  │               │  ← swap target
//   │           │  placeholder │               │
//   │           └──────────────┘               │
//   │  photo-01.png · 64×64 · png · 16.0 KB    │
//   │                                          │
//   │  [thumb][thumb][thumb][thumb][thumb]     │  ← click to swap
//   └──────────────────────────────────────────┘
//
// Note: the carbon-image plugin currently exposes decoded pixel data
// + metadata, but GPU texture upload to the scene-graph rasterizer is
// still pending (Phase 2 — see IMAGE_IMPL.md). This demo therefore
// shows the metadata + a placeholder rectangle, the same approach as
// the existing image-viewer example.

import { mount, createPersistentSignal, createSignal } from "carbon-mini-runtime";
import { createEffect, onMount } from "solid-js";

declare const __carbon_image_load_path: (path: string) => Promise<any>;

interface ImageMeta {
  width: number;
  height: number;
  format: string;
}

const IMAGES = [
  { label: "01", path: "assets/photo-01.png" },
  { label: "02", path: "assets/photo-02.jpg" },
  { label: "03", path: "assets/photo-03.png" },
  { label: "04", path: "assets/photo-04.png" },
  { label: "05", path: "assets/photo-05.png" },
];

function ImageGallery() {
  const [idx, setIdx] = createPersistentSignal<number>("gallery.idx", 0);
  const [info, setInfo] = createSignal<ImageMeta | null>(null);
  const [loading, setLoading] = createSignal(false);
  const [err, setErr] = createSignal("");

  const loadImage = (path: string) => {
    setLoading(true);
    setErr("");
    setInfo(null);
    __carbon_image_load_path(path)
      .then((img: any) => {
        setInfo({ width: img.width, height: img.height, format: img.format });
        setLoading(false);
      })
      .catch((e: any) => {
        setErr(String(e?.message ?? e));
        setLoading(false);
      });
  };

  // Initial load + reactively re-load on idx change.
  onMount(() => loadImage(IMAGES[idx()].path));
  createEffect(() => {
    loadImage(IMAGES[idx()].path);
  });

  return (
    <view class="p-6 gap-4 flex flex-col bg-white">
      <text class="text-2xl text-gray-900">carbon-image gallery</text>

      {/* main image area */}
      <view class="flex flex-col gap-2">
        <view
          class="rounded"
          style={{ width: 480, height: 320, backgroundColor: "#94a3b8" }}
        >
          <text class="text-white text-sm p-3">
            [main image: {IMAGES[idx()].path}]
          </text>
        </view>

        {/* metadata under the main image */}
        {loading() && <text class="text-gray-500">Loading…</text>}
        {err() !== "" && (
          <text style={{ color: "#ef4444" }}>error: {err()}</text>
        )}
        {info() !== null && (
          <view class="flex flex-col gap-1">
            <text class="text-base text-gray-800">{IMAGES[idx()].path}</text>
            <text class="text-gray-600">
              {info()!.width} × {info()!.height} · {info()!.format} ·{" "}
              {((info()!.width * info()!.height * 4) / 1024).toFixed(1)} KB RGBA8
            </text>
          </view>
        )}
      </view>

      {/* thumbnail strip */}
      <view class="flex gap-2">
        {IMAGES.map((img, i) => {
          const active = () => idx() === i;
          return (
            <view
              class="rounded"
              style={{
                width: 72,
                height: 72,
                backgroundColor: active() ? "#3b82f6" : "#e5e7eb",
              }}
              onClick={() => setIdx(i)}
            >
              <text
                class="p-2"
                style={{ color: active() ? "#ffffff" : "#374151" }}
              >
                {img.label}
              </text>
            </view>
          );
        })}
      </view>

      <text class="text-xs text-gray-500">
        click a thumbnail to swap. all images decoded by carbon-image native plugin.
      </text>
    </view>
  );
}

mount(() => <ImageGallery />);

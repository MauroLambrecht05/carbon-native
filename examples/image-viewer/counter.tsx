// image-viewer — demo for carbon-image native image loading.
// Shows dimensions and format of PNG/JPEG from assets/.
// GPU texture rendering is a Phase 2 TODO (see IMAGE_IMPL.md).

import { mount, createPersistentSignal } from "carbon-mini-runtime";
import { createSignal, createEffect, onMount } from "solid-js";

declare const __carbon_image_load_path: (path: string) => Promise<any>;

const IMAGES = [
  { label: "PNG", path: "assets/test.png" },
  { label: "JPEG", path: "assets/test.jpg" },
];

function ImageViewer() {
  const [idx, setIdx] = createPersistentSignal("viewer.idx", 0);
  const [info, setInfo] = createSignal<{ width: number; height: number; format: string } | null>(null);
  const [loading, setLoading] = createSignal(false);
  const [err, setErr] = createSignal("");

  const loadImage = (path: string) => {
    setLoading(true); setErr(""); setInfo(null);
    __carbon_image_load_path(path)
      .then((img: any) => { setInfo({ width: img.width, height: img.height, format: img.format }); setLoading(false); })
      .catch((e: any) => { setErr(String(e?.message ?? e)); setLoading(false); });
  };

  onMount(() => loadImage(IMAGES[idx()].path));
  createEffect(() => { loadImage(IMAGES[idx()].path); });

  return (
    <view class="p-6 gap-4 flex flex-col bg-white">
      <text class="text-2xl text-gray-900">carbon-image viewer</text>
      <view class="flex gap-2">
        {IMAGES.map((img, i) => (
          <view class="px-3 py-2 rounded" style={{ backgroundColor: idx() === i ? "#3b82f6" : "#e5e7eb", width: 80, height: 36 }} onClick={() => setIdx(i)}>
            <text style={{ color: idx() === i ? "#fff" : "#374151" }}>{img.label}</text>
          </view>
        ))}
      </view>
      {loading() && <text class="text-gray-500">Loading…</text>}
      {err() !== "" && <text style={{ color: "#ef4444" }}>Error: {err()}</text>}
      {info() !== null && (
        <view class="gap-2 flex flex-col">
          <text class="text-lg text-gray-800">{IMAGES[idx()].path}</text>
          <text class="text-gray-600">{info()!.width} × {info()!.height} · {info()!.format}</text>
          <text class="text-gray-600">{((info()!.width * info()!.height * 4) / 1024).toFixed(1)} KB RGBA8</text>
          <view class="rounded" style={{ width: 320, height: 200, backgroundColor: "#94a3b8" }}>
            <text class="text-white text-sm p-2">[Phase 2: GPU texture upload pending]</text>
          </view>
        </view>
      )}
    </view>
  );
}

mount(() => <ImageViewer />);

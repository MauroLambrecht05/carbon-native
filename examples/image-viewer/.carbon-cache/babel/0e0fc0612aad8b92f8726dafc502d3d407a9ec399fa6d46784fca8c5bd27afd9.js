// image-viewer — demo for carbon-image native image loading.
// Shows dimensions and format of PNG/JPEG from assets/.
// GPU texture rendering is a Phase 2 TODO (see IMAGE_IMPL.md).

import { mount, createPersistentSignal } from "carbon-mini-runtime";
import { createSignal, createEffect, onMount } from "solid-js";
declare const __carbon_image_load_path: (path: string) => Promise<any>;
const IMAGES = [{
  label: "PNG",
  path: "assets/test.png"
}, {
  label: "JPEG",
  path: "assets/test.jpg"
}];
function ImageViewer() {
  const [idx, setIdx] = createPersistentSignal("viewer.idx", 0);
  const [info, setInfo] = createSignal<{
    width: number;
    height: number;
    format: string;
  } | null>(null);
  const [loading, setLoading] = createSignal(false);
  const [err, setErr] = createSignal("");
  const loadImage = (path: string) => {
    setLoading(true);
    setErr("");
    setInfo(null);
    __carbon_image_load_path(path).then((img: any) => {
      setInfo({
        width: img.width,
        height: img.height,
        format: img.format
      });
      setLoading(false);
    }).catch((e: any) => {
      setErr(String(e?.message ?? e));
      setLoading(false);
    });
  };
  onMount(() => loadImage(IMAGES[idx()].path));
  createEffect(() => {
    loadImage(IMAGES[idx()].path);
  });
  return <view style={{
    padding: 24,
    gap: 16,
    display: "flex",
    "flex-direction": "column",
    background: "#ffffff"
  }}>
      <text style={{
      "font-size": 24,
      color: "#111827"
    }}>carbon-image viewer</text>
      <view style={{
      display: "flex",
      gap: 8
    }}>
        {IMAGES.map((img, i) => <view style={{
        "padding-left": 12,
        "padding-right": 12,
        "padding-top": 8,
        "padding-bottom": 8,
        "border-radius": 4,
        backgroundColor: idx() === i ? "#3b82f6" : "#e5e7eb",
        width: 80,
        height: 36
      }} onClick={() => setIdx(i)}>
            <text style={{
          color: idx() === i ? "#fff" : "#374151"
        }}>{img.label}</text>
          </view>)}
      </view>
      {loading() && <text style={{
      color: "#6b7280"
    }}>Loading…</text>}
      {err() !== "" && <text style={{
      color: "#ef4444"
    }}>Error: {err()}</text>}
      {info() !== null && <view style={{
      gap: 8,
      display: "flex",
      "flex-direction": "column"
    }}>
          <text style={{
        "font-size": 18,
        color: "#1f2937"
      }}>{IMAGES[idx()].path}</text>
          <text style={{
        color: "#4b5563"
      }}>{info()!.width} × {info()!.height} · {info()!.format}</text>
          <text style={{
        color: "#4b5563"
      }}>{(info()!.width * info()!.height * 4 / 1024).toFixed(1)} KB RGBA8</text>
          <view style={{
        "border-radius": 4,
        width: 320,
        height: 200,
        backgroundColor: "#94a3b8"
      }}>
            <text style={{
          color: "#ffffff",
          "font-size": 14,
          padding: 8
        }}>[Phase 2: GPU texture upload pending]</text>
          </view>
        </view>}
    </view>;
}
mount(() => <ImageViewer />);
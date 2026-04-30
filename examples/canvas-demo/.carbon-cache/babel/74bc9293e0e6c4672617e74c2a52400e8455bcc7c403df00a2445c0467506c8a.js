import { createComponent as _$createComponent } from "carbon-mini-runtime";
import { createTextNode as _$createTextNode } from "carbon-mini-runtime";
import { insertNode as _$insertNode } from "carbon-mini-runtime";
import { setProp as _$setProp } from "carbon-mini-runtime";
import { createElement as _$createElement } from "carbon-mini-runtime";
// canvas-demo / counter.tsx — Phase 1 GPU canvas demo.
//
// Exercises the wgpu-backed <canvas> intrinsic end-to-end:
//   - Lazy GPU device init (only happens on first <canvas> render)
//   - Offscreen RGBA texture allocation (400 × 300)
//   - LoadOp::Clear submit-and-readback every frame the user clicks
//   - tiny-skia composites the canvas pixels into the existing softbuffer
//
// Phase 2 will replace the bare clear() call with a custom three.js
// renderer producing real draw commands consumed by `execute_commands`.

import { mount, createPersistentSignal, createEffect } from "carbon-mini-runtime";

// Host bindings — declared here so TS doesn't complain. The runtime
// (runtimes/mini/src/main.rs::register_host_imports) installs these
// on the global object before the bundle is evaluated.
declare const __carbon_canvas_clear: (id: number, r: number, g: number, b: number, a: number) => void;
function App() {
  // RGB cycle: 0 = red, 1 = green, 2 = blue. Click the button to advance.
  const [phase, setPhase] = createPersistentSignal("canvas.phase", 0);
  let canvasId = 0;

  // When phase changes, repaint the canvas with the new color.
  // The effect runs once on mount (after onReady fires), so the
  // canvas shows red immediately even before any clicks.
  createEffect(() => {
    const p = phase();
    if (!canvasId) return; // canvas not ready yet
    const colors: Array<[number, number, number]> = [[1.0, 0.20, 0.20],
    // red
    [0.20, 0.85, 0.45],
    // green
    [0.30, 0.55, 0.95] // blue
    ];
    const [r, g, b] = colors[p % colors.length];
    __carbon_canvas_clear(canvasId, r, g, b, 1.0);
  });
  return (() => {
    var _el$ = _$createElement("view"),
      _el$2 = _$createElement("text"),
      _el$4 = _$createElement("text"),
      _el$6 = _$createElement("canvas"),
      _el$7 = _$createElement("view"),
      _el$8 = _$createElement("text");
    _$insertNode(_el$, _el$2);
    _$insertNode(_el$, _el$4);
    _$insertNode(_el$, _el$6);
    _$insertNode(_el$, _el$7);
    _$setProp(_el$, "style", {
      padding: 24,
      gap: 12,
      display: "flex",
      "flex-direction": "column",
      background: "#ffffff"
    });
    _$insertNode(_el$2, _$createTextNode(`carbon-mini canvas demo`));
    _$setProp(_el$2, "style", {
      "font-size": 24,
      color: "#111827"
    });
    _$insertNode(_el$4, _$createTextNode(`wgpu-backed offscreen texture, composited via softbuffer + tiny-skia.`));
    _$setProp(_el$4, "style", {
      "font-size": 16,
      color: "#374151"
    });
    _$setProp(_el$6, "width", 400);
    _$setProp(_el$6, "height", 300);
    _$setProp(_el$6, "onReady", info => {
      // Cache the GPU surface id; do the initial paint here directly
      // because Solid skips effect-reruns when the signal value didn't
      // change, so a no-op `setPhase((p) => p)` wouldn't repaint.
      canvasId = info.id;
      const colors: Array<[number, number, number]> = [[1.0, 0.20, 0.20], [0.20, 0.85, 0.45], [0.30, 0.55, 0.95]];
      const [r, g, b] = colors[phase() % colors.length];
      __carbon_canvas_clear(canvasId, r, g, b, 1.0);
    });
    _$insertNode(_el$7, _el$8);
    _$setProp(_el$7, "style", {
      padding: 12,
      background: "#3b82f6",
      "border-radius": 6,
      width: 220,
      height: 40
    });
    _$setProp(_el$7, "onClick", () => setPhase(p => (p + 1) % 3));
    _$insertNode(_el$8, _$createTextNode(`cycle color`));
    _$setProp(_el$8, "style", {
      color: "#ffffff",
      "font-size": 16
    });
    return _el$;
  })();
}
mount(() => _$createComponent(App, {}));
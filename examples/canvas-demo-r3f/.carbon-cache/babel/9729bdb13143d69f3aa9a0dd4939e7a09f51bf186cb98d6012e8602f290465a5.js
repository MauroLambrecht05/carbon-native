import { insert as _$insert } from "carbon-mini-runtime";
import { createComponent as _$createComponent } from "carbon-mini-runtime";
import { createTextNode as _$createTextNode } from "carbon-mini-runtime";
import { insertNode as _$insertNode } from "carbon-mini-runtime";
import { setProp as _$setProp } from "carbon-mini-runtime";
import { createElement as _$createElement } from "carbon-mini-runtime";
// canvas-demo-r3f / counter.tsx
//
// End-to-end demo of solid-three-fiber's idiomatic JSX path. Phase 5
// added carbon-vite-plugin-three-bridge to the build pipeline; that
// plugin lifts JSX nested inside `<Canvas>` into a builder fn that
// solid-three-fiber's runtime evaluates against the three.js renderer
// — so we get the dual-renderer ergonomics:
//
//   * `<view>` / `<text>` / `<canvas>` outside Canvas → carbon-mini
//     universal renderer (UI tree)
//   * `<mesh>` / `<boxGeometry>` / `<meshStandardMaterial>` inside
//     Canvas → solid-three-fiber renderer (three.js scene)
//
// Reactive props (signals) work in both spaces — Solid's effect graph
// re-runs the bridge's prop thunks whenever a signal changes, mutating
// the three.js object in place.

import { mount, createSignal } from "carbon-mini-runtime";
import { Canvas } from "solid-three-fiber";
declare const requestAnimationFrame: (cb: (t: number) => void) => number;
function App() {
  const [angle, setAngle] = createSignal(0);

  // Drive the spin via carbon-mini's rAF binding (the inner three.js
  // tree updates reactively as `angle()` changes).
  const tick = (_t: number) => {
    setAngle(a => a + 0.02);
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  return (() => {
    var _el$ = _$createElement("view"),
      _el$2 = _$createElement("text");
    _$insertNode(_el$, _el$2);
    _$setProp(_el$, "style", {
      padding: 16,
      background: "#f3f4f6"
    });
    _$insertNode(_el$2, _$createTextNode(`Phase 5: idiomatic JSX inside Canvas (spinning hot-pink cube)`));
    _$setProp(_el$2, "style", {
      "font-size": 16,
      color: "#111827"
    });
    _$insert(_el$, _$createComponent(Canvas, {
      style: {
        width: 600,
        height: 400
      },
      background: 0x111122,
      r3fBuild: h => [h("perspectiveCamera", {
        args: () => [75, 600 / 400, 0.1, 1000],
        position: () => [0, 0, 4]
      }, []), h("ambientLight", {
        intensity: () => 0.4
      }, []), h("directionalLight", {
        intensity: () => 1,
        position: () => [5, 5, 5]
      }, []), h("mesh", {
        "rotation-y": () => angle()
      }, [h("boxGeometry", {
        args: () => [1, 1, 1]
      }, []), h("meshStandardMaterial", {
        color: () => 0xff66aa
      }, [])])]
    }), null);
    return _el$;
  })();
}
mount(() => _$createComponent(App, {}));
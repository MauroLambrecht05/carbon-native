import { createComponent as _$createComponent } from "carbon-mini-runtime";
import { effect as _$effect } from "carbon-mini-runtime";
import { memo as _$memo } from "carbon-mini-runtime";
import { insert as _$insert } from "carbon-mini-runtime";
import { createTextNode as _$createTextNode } from "carbon-mini-runtime";
import { insertNode as _$insertNode } from "carbon-mini-runtime";
import { setProp as _$setProp } from "carbon-mini-runtime";
import { createElement as _$createElement } from "carbon-mini-runtime";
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
  return (() => {
    var _el$ = _$createElement("view"),
      _el$2 = _$createElement("text"),
      _el$4 = _$createElement("view");
    _$insertNode(_el$, _el$2);
    _$insertNode(_el$, _el$4);
    _$setProp(_el$, "style", {
      padding: 24,
      gap: 16,
      display: "flex",
      "flex-direction": "column",
      background: "#ffffff"
    });
    _$insertNode(_el$2, _$createTextNode(`carbon-image viewer`));
    _$setProp(_el$2, "style", {
      "font-size": 24,
      color: "#111827"
    });
    _$setProp(_el$4, "style", {
      display: "flex",
      gap: 8
    });
    _$insert(_el$4, () => IMAGES.map((img, i) => (() => {
      var _el$5 = _$createElement("view"),
        _el$6 = _$createElement("text");
      _$insertNode(_el$5, _el$6);
      _$setProp(_el$5, "onClick", () => setIdx(i));
      _$insert(_el$6, () => img.label);
      _$effect(_p$ => {
        var _v$ = {
            "padding-left": 12,
            "padding-right": 12,
            "padding-top": 8,
            "padding-bottom": 8,
            "border-radius": 4,
            backgroundColor: idx() === i ? "#3b82f6" : "#e5e7eb",
            width: 80,
            height: 36
          },
          _v$2 = {
            color: idx() === i ? "#fff" : "#374151"
          };
        _v$ !== _p$.e && (_p$.e = _$setProp(_el$5, "style", _v$, _p$.e));
        _v$2 !== _p$.t && (_p$.t = _$setProp(_el$6, "style", _v$2, _p$.t));
        return _p$;
      }, {
        e: undefined,
        t: undefined
      });
      return _el$5;
    })()));
    _$insert(_el$, (() => {
      var _c$ = _$memo(() => !!loading());
      return () => _c$() && (() => {
        var _el$7 = _$createElement("text");
        _$insertNode(_el$7, _$createTextNode(`Loading…`));
        _$setProp(_el$7, "style", {
          color: "#6b7280"
        });
        return _el$7;
      })();
    })(), null);
    _$insert(_el$, (() => {
      var _c$2 = _$memo(() => err() !== "");
      return () => _c$2() && (() => {
        var _el$9 = _$createElement("text"),
          _el$0 = _$createTextNode(`Error: `);
        _$insertNode(_el$9, _el$0);
        _$setProp(_el$9, "style", {
          color: "#ef4444"
        });
        _$insert(_el$9, err, null);
        return _el$9;
      })();
    })(), null);
    _$insert(_el$, (() => {
      var _c$3 = _$memo(() => info() !== null);
      return () => _c$3() && (() => {
        var _el$1 = _$createElement("view"),
          _el$10 = _$createElement("text"),
          _el$11 = _$createElement("text"),
          _el$12 = _$createTextNode(` × `),
          _el$13 = _$createTextNode(` · `),
          _el$14 = _$createElement("text"),
          _el$15 = _$createTextNode(` KB RGBA8`),
          _el$16 = _$createElement("view"),
          _el$17 = _$createElement("text");
        _$insertNode(_el$1, _el$10);
        _$insertNode(_el$1, _el$11);
        _$insertNode(_el$1, _el$14);
        _$insertNode(_el$1, _el$16);
        _$setProp(_el$1, "style", {
          gap: 8,
          display: "flex",
          "flex-direction": "column"
        });
        _$setProp(_el$10, "style", {
          "font-size": 18,
          color: "#1f2937"
        });
        _$insert(_el$10, () => IMAGES[idx()].path);
        _$insertNode(_el$11, _el$12);
        _$insertNode(_el$11, _el$13);
        _$setProp(_el$11, "style", {
          color: "#4b5563"
        });
        _$insert(_el$11, () => info()!.width, _el$12);
        _$insert(_el$11, () => info()!.height, _el$13);
        _$insert(_el$11, () => info()!.format, null);
        _$insertNode(_el$14, _el$15);
        _$setProp(_el$14, "style", {
          color: "#4b5563"
        });
        _$insert(_el$14, () => (info()!.width * info()!.height * 4 / 1024).toFixed(1), _el$15);
        _$insertNode(_el$16, _el$17);
        _$setProp(_el$16, "style", {
          "border-radius": 4,
          width: 320,
          height: 200,
          backgroundColor: "#94a3b8"
        });
        _$insertNode(_el$17, _$createTextNode(`[Phase 2: GPU texture upload pending]`));
        _$setProp(_el$17, "style", {
          color: "#ffffff",
          "font-size": 14,
          padding: 8
        });
        return _el$1;
      })();
    })(), null);
    return _el$;
  })();
}
mount(() => _$createComponent(ImageViewer, {}));
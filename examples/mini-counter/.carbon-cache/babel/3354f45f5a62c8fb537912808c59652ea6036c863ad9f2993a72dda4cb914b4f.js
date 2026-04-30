import { createComponent as _$createComponent } from "carbon-mini-runtime";
import { insert as _$insert } from "carbon-mini-runtime";
import { createTextNode as _$createTextNode } from "carbon-mini-runtime";
import { insertNode as _$insertNode } from "carbon-mini-runtime";
import { setProp as _$setProp } from "carbon-mini-runtime";
import { createElement as _$createElement } from "carbon-mini-runtime";
// counter.tsx — Phase 1A demo: real Solid TSX + Tailwind + transforms plugin.
//
// What's exercised here:
//   - JSX intrinsics from carbon-mini-runtime  (<view>, <text>)
//   - Tailwind utility classes (compiled to inline style at build time —
//     the runtime never sees the class names)
//   - Inline style overrides Tailwind on conflict
//   - console.log call (stripped in production builds by transforms plugin)
//   - if (DEBUG) {} block (also stripped in production)

import { mount, createPersistentSignal } from "carbon-mini-runtime";
declare const DEBUG: boolean;
function Counter() {
  // createPersistentSignal: value survives `carbon dev` HMR reloads.
  // Edit any text/styling in this file, save, and the count stays put.
  const [count, setCount] = createPersistentSignal("counter.count", 0);

  // Both of these get stripped by carbon-transforms in `vite build`:
  void 0;
  return (() => {
    var _el$ = _$createElement("view"),
      _el$2 = _$createElement("text"),
      _el$4 = _$createElement("text"),
      _el$5 = _$createTextNode(`Count: `),
      _el$6 = _$createElement("view"),
      _el$7 = _$createElement("text");
    _$insertNode(_el$, _el$2);
    _$insertNode(_el$, _el$4);
    _$insertNode(_el$, _el$6);
    _$setProp(_el$, "style", {
      padding: 24,
      gap: 12,
      display: "flex",
      "flex-direction": "column",
      background: "#ffffff"
    });
    _$insertNode(_el$2, _$createTextNode(`carbon-mini counter 3`));
    _$setProp(_el$2, "style", {
      "font-size": 24,
      color: "#111827"
    });
    _$insertNode(_el$4, _el$5);
    _$setProp(_el$4, "style", {
      "font-size": 18,
      color: "#374151"
    });
    _$insert(_el$4, count, null);
    _$insertNode(_el$6, _el$7);
    _$setProp(_el$6, "style", {
      padding: 12,
      background: "#3b82f6",
      "border-radius": 6,
      width: 180,
      height: 40
    });
    _$setProp(_el$6, "onClick", () => setCount(c => c + 1));
    _$insertNode(_el$7, _$createTextNode(`Increment`));
    _$setProp(_el$7, "style", {
      color: "#ffffff",
      "font-size": 16
    });
    return _el$;
  })();
}
mount(() => _$createComponent(Counter, {}));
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
  return <view style={{
    padding: 24,
    gap: 12,
    display: "flex",
    "flex-direction": "column",
    background: "#ffffff"
  }}>
      <text style={{
      "font-size": 24,
      color: "#111827"
    }}>carbon-mini counter 3</text>
      <text style={{
      "font-size": 18,
      color: "#374151"
    }}>Count: {count()}</text>
      <view style={{
      padding: 12,
      background: "#3b82f6",
      "border-radius": 6,
      width: 180,
      height: 40
    }} onClick={() => setCount(c => c + 1)}>
        <text style={{
        color: "#ffffff",
        "font-size": 16
      }}>Increment</text>
      </view>
    </view>;
}
mount(() => <Counter />);
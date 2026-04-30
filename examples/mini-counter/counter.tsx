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
  console.log("counter mounting");
  if (DEBUG) {
    console.log("DEBUG mode active — extra checks would run here");
  }

  return (
    <view class="p-6 gap-3 flex flex-col bg-white">
      <text class="text-2xl text-gray-900">carbon-mini counter</text>
      <text class="text-lg text-gray-700">Count: {count()}</text>
      <view
        class="p-3 bg-blue-500 rounded-md"
        style={{ width: 180, height: 40 }}
        onClick={() => setCount((c) => c + 1)}
      >
        <text class="text-white text-base">Increment</text>
      </view>
    </view>
  );
}

mount(() => <Counter />);

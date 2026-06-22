// App.tsx — your starting point. Edit and `carbon dev` will hot-reload
// while preserving Solid signal values.
//
// This template uses Tailwind class strings — only static class strings
// get compiled by the Tailwind plugin. For dynamic styling fall back to
// inline `style={{...}}`.

import { mount, createPersistentSignal } from "carbon-mini-runtime";

function App() {
  const [count, setCount] = createPersistentSignal("counter.count", 0);

  return (
    <view class="p-7 gap-4 flex flex-col bg-slate-900" style={{ width: "100%", height: "100%" }}>
      <text class="text-2xl text-slate-100">@@DISPLAY@@</text>
      <text class="text-sm text-slate-400">Edit App.tsx and save to hot-reload.</text>

      <view class="p-6 gap-3 flex flex-col bg-slate-800 rounded-xl items-center" style={{ width: 240 }}>
        <text class="text-xs text-slate-400">COUNT</text>
        <text class="text-5xl text-slate-100">{count()}</text>
      </view>

      <view class="gap-2 flex flex-row">
        <view
          class="p-3 bg-red-500 rounded-md flex items-center justify-center"
          style={{ width: 110, height: 44 }}
          onClick={() => setCount(c => c - 1)}
        >
          <text class="text-white text-base">Decrement</text>
        </view>
        <view
          class="p-3 bg-blue-500 rounded-md flex items-center justify-center"
          style={{ width: 110, height: 44 }}
          onClick={() => setCount(c => c + 1)}
        >
          <text class="text-white text-base">Increment</text>
        </view>
      </view>
    </view>
  );
}

mount(() => <App />);

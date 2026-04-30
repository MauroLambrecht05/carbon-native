// counter.tsx — your starting point. Edit and `carbon dev` will hot-reload
// while preserving Solid signal values.

import { mount, createPersistentSignal } from "carbon-mini-runtime";

function Counter() {
  // createPersistentSignal: value survives `carbon dev` HMR reloads.
  // Edit any text/styling in this file, save, and the count stays put.
  const [count, setCount] = createPersistentSignal("counter.count", 0);

  return (
    <view class="p-6 gap-3 flex flex-col bg-white">
      <text class="text-2xl text-gray-900">@@DISPLAY@@</text>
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

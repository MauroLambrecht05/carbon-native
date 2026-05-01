// counter.tsx — your starting point. Edit and `carbon dev` will hot-reload
// while preserving Solid signal values.

import { mount, createPersistentSignal } from "carbon-mini-runtime";

function Counter() {
  // createPersistentSignal: value survives `carbon dev` HMR reloads.
  // Edit any text/styling in this file, save, and the count stays put.
  const [count, setCount] = createPersistentSignal("counter.count", 0);

  return (
    <view class="p-6 gap-3 flex flex-col bg-white">
      <text class="text-2xl text-gray-900">Counter Demo</text>
      <text class="text-lg text-gray-700">Current count: {count()}</text>
      <view class="gap-2 flex flex-row">
        <view
          class="p-3 bg-green-500 rounded-md"
          style={{ width: 120, height: 40 }}
          onClick={() => setCount((c) => c - 1)}
        >
          <text class="text-white text-base">Decrement</text>
        </view>
        <view
          class="p-3 bg-blue-500 rounded-md"
          style={{ width: 120, height: 40 }}
          onClick={() => setCount((c) => c + 1)}
        >
          <text class="text-white text-base">Increment</text>
        </view>
      </view>
    </view>
  );
}

mount(() => <Counter />);

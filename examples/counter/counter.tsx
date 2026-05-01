// counter.tsx — your starting point. Edit and `carbon dev` will hot-reload
// while preserving Solid signal values.

// counter.tsx — your starting point. Edit and `carbon dev` will hot-reload
// while preserving Solid signal values.

import { mount, createPersistentSignal } from "carbon-mini-runtime";
import { format } from "date-fns";

function Counter() {
  // Test: date-fns (pure date utilities, no crypto)
  const [count, setCount] = createPersistentSignal("counter.count", 0);
  const [timestamp] = createPersistentSignal("timestamp", format(new Date(), "HH:mm:ss"));

  return (
    <view class="p-6 gap-3 flex flex-col bg-white">
      <text class="text-2xl text-gray-900">Counter + date-fns</text>
      <text class="text-lg text-gray-700">Count: {count()}</text>
      <text class="text-sm text-gray-600">Timestamp: {timestamp()}</text>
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

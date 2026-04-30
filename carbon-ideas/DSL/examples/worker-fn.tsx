// `worker fn` runs on the engine thread. Closure captures of UI-thread
// state are rejected at compile time; transferable typed arrays cross
// the boundary cheaply via msgpack-ext.

import { createSignal } from "solid-js";
import { Button, Text, View } from "@carbon/runtime";

const SAMPLE_RATE = 48_000; // module-level const-literal — worker-safe.

worker fn renderSpectrum(samples: Float32Array): Float32Array {
  // Pure math + a const-literal capture. No UI bindings; analyser is happy.
  const bins = new Float32Array(samples.length / 2);
  for (let i = 0; i < bins.length; i++) {
    const re = samples[2 * i];
    const im = samples[2 * i + 1];
    bins[i] = Math.sqrt(re * re + im * im) / SAMPLE_RATE;
  }
  return bins;
}

export function Analyser({ buffer }: { buffer: Float32Array }) {
  const [peak, setPeak] = createSignal(0);

  return (
    <View>
      <Text>peak: {peak().toFixed(3)}</Text>
      <Button onPress={async () => {
        const spectrum = await renderSpectrum(buffer);
        let p = 0;
        for (const v of spectrum) if (v > p) p = v;
        setPeak(p);
      }}>analyse</Button>
    </View>
  );
}

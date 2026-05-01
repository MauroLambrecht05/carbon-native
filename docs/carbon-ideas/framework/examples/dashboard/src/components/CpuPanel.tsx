// Native signal from a sysinfo plugin, sampled into a ring buffer, drawn
// via a `draw` block compiled by the DSL. The Suspense parent holds the
// fallback until the first sample arrives.

import { signal, derive, onFrame } from "@carbon/char";

@needs("plugin:sysinfo")

native signal cpuNow = sysinfo::cpu_usage; // number, payload from manifest

const HISTORY = 120;

export function CpuPanel() {
  // Ring buffer of recent samples, fed by an onFrame hook so we get one
  // tick per visible frame regardless of the plugin's emit rate (which
  // nativeSignal already coalesces to "latest").
  const history = signal<number[]>(new Array(HISTORY).fill(0), { equals: false });

  onFrame(() => {
    const arr = history();
    arr.shift();
    arr.push(cpuNow());
    history.set(arr);
  });

  const latest = derive(() => cpuNow());

  return (
    <View style={{ flex: 1, padding: 12, background: "#16161a", gap: 8 }}>
      <Text style={{ color: "#fff", fontSize: 14 }}>CPU</Text>
      <Text style={{ color: "#7c5cff", fontSize: 32 }}>
        {() => `${latest().toFixed(1)}%`}
      </Text>
      <Sparkline data={history} w={240} h={48} />
    </View>
  );
}

draw Sparkline({ data, w, h }: { data: () => number[]; w: number; h: number }) {
  rect(0, 0, w, h, { fill: "#0e0e10" });
  const series = data();
  if (series.length < 2) return;
  const max = Math.max(1, ...series);
  path((p) => {
    for (let i = 0; i < series.length; i++) {
      const x = (i / (series.length - 1)) * w;
      const y = h - (series[i] / max) * h;
      i === 0 ? p.moveTo(x, y) : p.lineTo(x, y);
    }
  }, { stroke: "#7c5cff", strokeWidth: 1.5 });
}

// One `draw` block calling another. The inner ops splice into the
// outer's op-list under the same paint pass — no extra GPU calls.

import { View } from "@carbon/runtime";

draw Axis({ x, y, w, h }: { x: number; y: number; w: number; h: number }) {
  line(x, y, x + w, y, { stroke: "#444", strokeWidth: 1 });
  line(x, y, x, y - h, { stroke: "#444", strokeWidth: 1 });
}

draw Bars({
  data, x, y, w, h, fill = "#7c5cff",
}: {
  data: number[]; x: number; y: number; w: number; h: number; fill?: string;
}) {
  const max = Math.max(...data);
  const bw = w / data.length;
  for (let i = 0; i < data.length; i++) {
    const bh = (data[i] / max) * h;
    rect(x + i * bw, y - bh, bw - 2, bh, { fill });
  }
}

draw BarChart({ data, w, h }: { data: number[]; w: number; h: number }) {
  // Composition: child draw blocks splice their ops in.
  Axis({ x: 24, y: h - 24, w: w - 48, h: h - 48 });
  Bars({ data, x: 24, y: h - 24, w: w - 48, h: h - 48 });
}

export function Card({ samples }: { samples: number[] }) {
  return (
    <View style={{ padding: 12 }}>
      <BarChart data={samples} w={320} h={120} />
    </View>
  );
}

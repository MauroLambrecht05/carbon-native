// `draw` blocks compile to flat Skia op lists — no per-primitive component
// tree. Use for charts, terminals, custom controls, anything where you'd
// otherwise build a thicket of <View>s.

import { View } from "@carbon/runtime";

draw Sparkline({
  data, w, h, stroke = "#7c5cff",
}: { data: number[]; w: number; h: number; stroke?: string }) {
  rect(0, 0, w, h, fill: "#1a1a1f");
  if (data.length < 2) return;

  const max = Math.max(...data);
  const min = Math.min(...data);
  const range = max - min || 1;

  path((p) => {
    for (const [i, v] of data.entries()) {
      const x = (i / (data.length - 1)) * w;
      const y = h - ((v - min) / range) * h;
      i === 0 ? p.moveTo(x, y) : p.lineTo(x, y);
    }
  }, { stroke, strokeWidth: 1.5 });
}

export function Card({ samples }: { samples: number[] }) {
  return (
    <View style={{ padding: 12 }}>
      <Sparkline data={samples} w={240} h={48} />
    </View>
  );
}

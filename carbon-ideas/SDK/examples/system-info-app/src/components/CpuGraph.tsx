/**
 * CpuGraph — sparkline of recent CPU samples.
 *
 * This component is the example app's `draw` block demonstration.
 * Carbon DSL `draw` blocks lower into a scene-graph instruction list;
 * for clarity the original DSL is shown in a comment, and the lowered
 * Skia-shaped instructions are emitted by hand below. In a real
 * project the Babel preset (`babel-preset-carbon-dsl`) does this
 * lowering for you; we hand-write here so the example builds even
 * without the preset wired in.
 */

import { View, Text, listen } from "@carbon/runtime";
import { drawNode } from "@carbon/runtime/draw";
import { cpuSamples } from "../stores/sysStore";
import { onCleanup } from "solid-js";

// ─── Original DSL (compile-time) ──────────────────────────────────────
//
//   draw cpuSparkline(samples: number[]) {
//     using path = Path.start();
//     for (const [i, s] of samples.entries()) {
//       path.lineTo(i * 4, 64 - s * 64);
//     }
//     stroke(path, { color: "#7c5cff", width: 1.5 });
//   }
//
// ─── Lowered output (what babel-preset-carbon-dsl emits) ──────────────

function cpuSparkline(samples: number[]) {
  // Each `draw` block lowers to a function returning a
  // SceneGraphPatch. The runtime applies the patch on the next frame
  // tick scheduled by the host's frame loop.
  return drawNode((ctx) => {
    const path = ctx.path();
    samples.forEach((s, i) => {
      const x = i * 4;
      const y = 64 - s * 64;
      if (i === 0) path.moveTo(x, y);
      else path.lineTo(x, y);
    });
    ctx.stroke(path, { color: "#7c5cff", width: 1.5 });
    // path is implicitly disposed when the draw block exits — the DSL
    // `using` keyword lowers to ctx tracking the resource and calling
    // dispose on the way out of the patch builder.
  });
}

export function CpuGraph() {
  // Subscribe to the plugin's 1Hz cpu_sample stream; the store
  // accumulates the last 64 samples on our behalf.
  const off = listen<{ value: number }>("sysinfo::cpu_sample", (e) => {
    cpuSamples.push(e.payload.value);
  });
  onCleanup(off);

  return (
    <View style={{ padding: 12, background: "#1a1a1f", borderRadius: 8, gap: 6 }}>
      <Text style={{ color: "#ffffff", fontWeight: 600 }}>CPU</Text>
      {cpuSparkline(cpuSamples.values())}
    </View>
  );
}

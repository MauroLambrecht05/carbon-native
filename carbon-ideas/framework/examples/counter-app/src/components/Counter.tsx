import { signal } from "@carbon/char";

export function Counter() {
  const count = signal(0);

  return (
    <View style={{ gap: 12, alignItems: "center" }}>
      <Text style={{ fontSize: 48, color: "#ffffff" }}>{count()}</Text>
      <View style={{ flexDirection: "row", gap: 8 }}>
        <Button onPress={() => count.update((n) => n - 1)}>-</Button>
        <Button onPress={() => count.set(0)}>reset</Button>
        <Button onPress={() => count.update((n) => n + 1)}>+</Button>
      </View>
      <Bar value={count} />
    </View>
  );
}

// `draw` block from the DSL — no per-segment <View> overhead.
draw Bar({ value }: { value: () => number }) {
  const w = 200, h = 8;
  rect(0, 0, w, h, fill: "#1a1a1f");
  const n = Math.max(0, Math.min(20, value()));
  rect(0, 0, (n / 20) * w, h, fill: "#7c5cff");
}

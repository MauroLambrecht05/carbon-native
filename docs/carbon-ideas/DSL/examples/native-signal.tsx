// Subscribing to a plugin event as a Solid signal — no manual listen/cleanup.

import { Text, View } from "@carbon/runtime";

@needs("plugin:sysinfo")

// Signal type comes from the event payload in the plugin manifest.
native signal cpu     = sysinfo::cpu_usage;   // number
native signal memUsed = sysinfo::memory_used; // bigint

export function Stats() {
  return (
    <View style={{ gap: 4 }}>
      <Text>CPU: {cpu().toFixed(1)}%</Text>
      <Text>Mem: {(Number(memUsed()) / 1e9).toFixed(2)} GB</Text>
    </View>
  );
}

/**
 * ProcessList — uses a `using` resource handle to subscribe to a
 * streaming command. The plugin returns a `Watcher` handle whose
 * disposer tells the host to free the resource and stop the worker
 * task.
 */

import { Text, View, invoke, type Handle } from "@carbon/runtime";
import { createSignal, onCleanup, onMount } from "solid-js";

type Process = { pid: number; name: string; cpu: number; rss_mb: number };

type WatchHandle = Handle<"ProcessWatcher"> & {
  events(): AsyncIterable<{ kind: "snapshot"; rows: Process[] }>;
};

export function ProcessList() {
  const [rows, setRows] = createSignal<Process[]>([]);

  onMount(async () => {
    // `using` lowers to TC39 explicit resource management; the handle
    // is disposed on cleanup, which sends HandleRelease over IPC.
    using watcher: WatchHandle = await invoke("sysinfo::watch_processes", {
      top_n: 8,
      interval_ms: 1500,
    });
    onCleanup(() => watcher[Symbol.dispose]());

    for await (const ev of watcher.events()) {
      if (ev.kind === "snapshot") setRows(ev.rows);
    }
  });

  return (
    <View style={{ padding: 12, background: "#1a1a1f", borderRadius: 8, gap: 4, flex: 1 }}>
      <Text style={{ color: "#ffffff", fontWeight: 600 }}>Top processes</Text>
      {rows().map((p) => (
        <View style={{ flexDirection: "row", justifyContent: "space-between" }}>
          <Text style={{ color: "#dddddd" }}>{p.name}</Text>
          <Text style={{ color: "#888888" }}>
            {p.cpu.toFixed(1)}%   {p.rss_mb.toFixed(0)} MiB
          </Text>
        </View>
      ))}
    </View>
  );
}

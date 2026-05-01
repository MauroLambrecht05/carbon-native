// Async data via a native command + suspensified promise. The For
// component re-uses scene-graph nodes when items are reordered.

import { signal, suspensify, For } from "@carbon/char";

@needs("plugin:sysinfo")

native fn listProcesses = sysinfo.list_processes;

interface Proc { pid: number; name: string; mem: number }

export function ProcessList() {
  const procs = signal<Proc[]>([]);

  // Trigger a suspension on first render — the parent <Suspense> shows
  // its fallback until the promise settles.
  throw suspensify(
    listProcesses().then((rows) => {
      procs.set(rows.slice().sort((a, b) => b.mem - a.mem).slice(0, 20));
    }),
  );
  // Note: this `throw` runs only on the first render. After resolution
  // Suspense re-renders this component and the throw is gone because
  // Suspense remembers the resolved state. (The DSL/runtime owns the
  // bookkeeping; user code is just the throw.)

  return (
    <View style={{ flex: 1, gap: 4, padding: 12, background: "#16161a" }}>
      <Text style={{ color: "#fff", fontSize: 14 }}>Processes</Text>
      <For each={procs}>
        {(p) => (
          <View style={{ flexDirection: "row", gap: 8 }}>
            <Text style={{ color: "#aaa", width: 48 }}>{() => String(p().pid)}</Text>
            <Text style={{ color: "#fff", flex: 1 }}>{() => p().name}</Text>
            <Text style={{ color: "#7c5cff" }}>
              {() => `${(p().mem / 1e6).toFixed(1)} MB`}
            </Text>
          </View>
        )}
      </For>
    </View>
  );
}

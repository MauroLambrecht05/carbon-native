import { Text, View, invoke, listen } from "@carbon/runtime";
import { createSignal, onCleanup, onMount } from "solid-js";

type HostInfo = {
  os: string;
  arch: string;
  hostname: string;
  cores: number;
  memory_mb: number;
  /** Set only if net.http was granted; null otherwise. */
  geo: { country: string; city: string } | null;
};

export function HostFacts() {
  const [info, setInfo] = createSignal<HostInfo | null>(null);
  const [warning, setWarning] = createSignal<string | null>(null);

  onMount(async () => {
    try {
      setInfo(await invoke<HostInfo>("sysinfo::whoami"));
    } catch (e) {
      setWarning((e as Error).message);
    }
  });

  // The plugin announces itself once on load. We wait for it so the UI
  // can show a "loading" state instead of an empty panel during the
  // first 100ms of `carbon dev` startup.
  const off = listen<{ plugin: string; version: string }>(
    "sysinfo::ready",
    () => {
      // Re-fetch after reload so a hot-reload picks up new fields.
      invoke<HostInfo>("sysinfo::whoami").then(setInfo).catch(() => {});
    },
  );
  onCleanup(off);

  return (
    <View style={{ padding: 12, background: "#1a1a1f", borderRadius: 8, gap: 4 }}>
      {warning() && (
        <Text style={{ color: "#ff6b6b" }}>error: {warning()}</Text>
      )}
      {!info() && !warning() && (
        <Text style={{ color: "#888" }}>loading host info…</Text>
      )}
      {info() && (
        <>
          <Text style={{ color: "#ffffff", fontWeight: 600 }}>
            {info()!.hostname} · {info()!.os} ({info()!.arch})
          </Text>
          <Text style={{ color: "#cccccc" }}>
            {info()!.cores} cores · {(info()!.memory_mb / 1024).toFixed(1)} GiB RAM
          </Text>
          {info()!.geo && (
            <Text style={{ color: "#888888" }}>
              {info()!.geo!.city}, {info()!.geo!.country}
            </Text>
          )}
        </>
      )}
    </View>
  );
}

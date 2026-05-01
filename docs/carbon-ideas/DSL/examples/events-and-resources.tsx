// `on` blocks subscribe to plugin events with cleanup tied to the
// component lifecycle. `using` handles auto-release native resources.

import { createSignal } from "solid-js";
import { Button, Text, View } from "@carbon/runtime";

@needs("plugin:my-plugin", "fs:read:./logs")

native fn openLog = fs.open;

export function LogPane() {
  const [lines, setLines] = createSignal<string[]>([]);
  const [status, setStatus] = createSignal("idle");

  on my-plugin.ready (p) {
    setStatus(`plugin ${p.plugin} v${p.version} ready`);
  }

  async function reload() {
    using fh = await openLog({ path: "./logs/app.log", mode: "r" });
    const text = await fh.readAll();
    setLines(text.split("\n"));
    // fh.close() runs here automatically — even if readAll throws.
  }

  return (
    <View>
      <Text>{status()}</Text>
      <Button onPress={reload}>reload</Button>
      <View>
        {lines().map((l) => <Text>{l}</Text>)}
      </View>
    </View>
  );
}

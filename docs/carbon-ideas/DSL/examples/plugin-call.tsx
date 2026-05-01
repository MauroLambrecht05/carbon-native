// Calling a Rust/Zig plugin from a Solid component, type-safe via the DSL.

import { createSignal } from "solid-js";
import { Button, Text, View } from "@carbon/runtime";

@needs("plugin:my-plugin")

native fn ping = my-plugin.ping;
native fn echo = my-plugin.echo;

export function Demo() {
  const [reply, setReply] = createSignal<string>("");

  return (
    <View style={{ gap: 8 }}>
      <Text>{reply()}</Text>

      <Button onPress={async () => {
        const r = await ping();
        //    ^? { message: string; calls: number }
        setReply(`pong ${r.calls}`);
      }}>ping</Button>

      <Button onPress={async () => {
        const r = await echo({ message: "hello" });
        //    ^? { greeting: string; message: string; length: number }
        setReply(`${r.greeting} ${r.message} (${r.length})`);
      }}>echo</Button>
    </View>
  );
}

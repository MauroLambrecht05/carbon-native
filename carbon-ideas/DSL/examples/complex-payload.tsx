// `native signal` for an event whose payload is a discriminated union.
// The DSL infers `T | null` as the initial type and lets user code
// narrow on the discriminator.

import { Show } from "solid-js";
import { Text, View } from "@carbon/runtime";

@needs("plugin:device-events")

native signal device = device-events::status;
//        ^? Signal<
//             | { kind: "ready"; battery: number }
//             | { kind: "charging"; rate: number; battery: number }
//             | { kind: "off" }
//             | null
//           >

export function DeviceBadge() {
  return (
    <View>
      <Show when={device()} fallback={<Text>—</Text>}>
        {(v) => {
          const s = v();
          if (s.kind === "ready")    return <Text>battery {s.battery}%</Text>;
          if (s.kind === "charging") return <Text>charging at {s.rate}W</Text>;
          return <Text>off</Text>;
        }}
      </Show>
    </View>
  );
}

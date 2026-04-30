import type { Commands } from "@carbon/types/plugins/my-plugin";
import { __invokeTyped } from "@carbon/dsl-runtime";
const ping = __invokeTyped("my-plugin::ping");
const echo = __invokeTyped("my-plugin::echo");
export async function go() {
  const r = await echo({ message: "hi" });
  return r.length;
}

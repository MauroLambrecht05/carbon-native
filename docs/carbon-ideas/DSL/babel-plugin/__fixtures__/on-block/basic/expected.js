import { listen } from "@carbon/runtime";
import { onCleanup } from "solid-js";
export function Pane() {
  onCleanup(listen("my-plugin::ready", (p) => {
    console.log("ready", p.version);
  }));
  return null;
}

import { nativeSignal } from "@carbon/runtime";
const cpu = nativeSignal("sysinfo::cpu_usage", 0);
const memUsed = nativeSignal("sysinfo::memory_used", 0n);
export function Stats() {
  return cpu() + Number(memUsed());
}

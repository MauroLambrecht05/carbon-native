native signal cpu = sysinfo::cpu_usage;
native signal memUsed = sysinfo::memory_used;

export function Stats() {
  return cpu() + Number(memUsed());
}

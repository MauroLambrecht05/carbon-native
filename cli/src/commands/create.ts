// `carbon create <name>` — scaffold a new app from a template. Stubbed until
// we ship a real template registry. The plan: copy from carbon-native/templates/
// (which we'll add in Phase 1A alongside real-JSX support).

import { log } from "../log.ts";

export async function createCommand(_rest: string[]): Promise<number> {
  log.warn(
    `carbon create is not implemented yet. For now, copy examples/hello/ as a starting point.`,
  );
  return 1;
}

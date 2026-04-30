// Tiny console wrapper. picocolors handles "no TTY" / "FORCE_COLOR" cleanly.

import pc from "picocolors";

export const log = {
  info: (msg: string) => console.log(`${pc.cyan("›")} ${msg}`),
  step: (msg: string) => console.log(`${pc.dim("·")} ${pc.dim(msg)}`),
  success: (msg: string) => console.log(`${pc.green("✓")} ${msg}`),
  warn: (msg: string) => console.warn(`${pc.yellow("!")} ${msg}`),
  error: (msg: string) => console.error(`${pc.red("✗")} ${msg}`),
  raw: (msg: string) => console.log(msg),
};

export const c = pc;

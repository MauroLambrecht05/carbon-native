// Shell-side functions. In v0.1 these live in a separate file because the
// SWC auto-extraction plugin isn't built yet. v0.2 task: write @shell
// functions in App.tsx, plugin extracts them here at build time.
//
// The build pipeline copies this file (transpiled to plain JS) to dist/shell.js,
// which carbon-runtime loads into rquickjs and watches for changes.

// Host-bound globals exposed by carbon-runtime (capability-checked at runtime
// based on carbon.toml). These would be `import { fs, system } from "@carbon/host"`
// in v0.2 once the package is published.
declare const __carbon_fs_write: (path: string, data: string) => void;
declare const __carbon_fs_read: (path: string) => string;
declare const __carbon_app_data_dir: () => string;

// The runtime's IPC dispatcher calls into __carbon_dispatch with the
// function name + serialized args.
(globalThis as any).__carbon_dispatch = (fnName: string, argsJson: string) => {
  const args = JSON.parse(argsJson);
  const handlers: Record<string, (...args: any[]) => any> = {
    loadCount,
    saveCount,
    appInfo,
  };
  const h = handlers[fnName];
  if (!h) throw new Error(`unknown shell fn: ${fnName}`);
  return h(...args);
};

// @shell @cap("fs.read")
function loadCount(): number {
  try {
    const path = __carbon_app_data_dir() + "/count.txt";
    const text = __carbon_fs_read(path);
    return Number(text) || 0;
  } catch {
    return 0;
  }
}

// @shell @cap("fs.write")
function saveCount(n: number): string {
  const path = __carbon_app_data_dir() + "/count.txt";
  __carbon_fs_write(path, String(n));
  return path;
}

// @shell
function appInfo() {
  return {
    name: "Carbon Hello",
    version: "0.1.0",
    appDataDir: __carbon_app_data_dir(),
  };
}

console.log("[shell] carbon-native shell loaded");

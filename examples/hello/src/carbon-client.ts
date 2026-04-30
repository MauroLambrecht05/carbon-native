// carbon-client — the typed RPC bridge baked into the UI bundle.
//
// In v0.1 this is a thin manual stub: invoke("name", [args]) → IPC → shell.
// v0.2 task: SWC plugin generates `import { saveCount } from "@/shell"` style
// stubs so user code calls shell functions like ordinary imports.

interface Pending {
  resolve: (value: any) => void;
  reject: (err: any) => void;
}

const pending = new Map<number, Pending>();
let nextId = 1;

window.addEventListener("carbon:ipc", (ev: Event) => {
  try {
    const data = (ev as MessageEvent).data;
    const obj = typeof data === "string" ? JSON.parse(data) : data;
    const p = pending.get(obj.id);
    if (!p) return;
    pending.delete(obj.id);
    if ("error" in obj) p.reject(new Error(obj.error));
    else p.resolve(obj.ok);
  } catch (e) {
    console.error("carbon:ipc parse error", e);
  }
});

export function invoke<T = unknown>(fn: string, args: unknown[] = []): Promise<T> {
  const id = nextId++;
  return new Promise<T>((resolve, reject) => {
    pending.set(id, { resolve, reject });
    const body = JSON.stringify({ id, fn, args });
    // wry's window.ipc.postMessage is the runtime->shell channel
    if (typeof (window as any).ipc?.postMessage === "function") {
      (window as any).ipc.postMessage(body);
    } else {
      pending.delete(id);
      reject(new Error("carbon-runtime IPC bridge not available"));
    }
    setTimeout(() => {
      if (pending.has(id)) {
        pending.delete(id);
        reject(new Error(`invoke timeout: ${fn}`));
      }
    }, 30000);
  });
}

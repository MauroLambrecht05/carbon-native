// COMPILE-ERROR EXAMPLE — included to demonstrate the diagnostic.
//
// The worker body captures `peak` (a Solid signal accessor declared on
// the UI thread). The DSL plugin emits WRK001 with a code-frame error
// pointing at the capture site.

import { createSignal } from "solid-js";

const [peak, setPeak] = createSignal(0);

// Expected diagnostic:
//   carbon-dsl[WRK001]: `worker fn` body captures UI-thread binding
//   `peak` declared at examples/worker-fn-rejected.tsx:9:7 — workers
//   run on the engine thread.
worker fn doubled(): number {
  return peak() * 2;
}

export { setPeak };

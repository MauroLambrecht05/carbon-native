// Re-exports for `on` blocks and `native signal` lowering. The DSL
// emits `import { listen, nativeSignal } from "@carbon/dsl-runtime"` —
// this module is the indirection that lets us swap between Solid and
// Char without touching lowered code.
//
// The runtime-target switch is at compile time: in Solid mode the DSL
// emits imports from `@carbon/runtime` directly; in Char mode it emits
// imports from `@carbon/char`. This file is the third option:
// always-imported helpers that wrap whichever underlying runtime is
// loaded at runtime. It exists so user code that imports
// `@carbon/dsl-runtime` directly (rare) gets a uniform surface.

export { listen } from "@carbon/runtime";
export { nativeSignal } from "@carbon/runtime";

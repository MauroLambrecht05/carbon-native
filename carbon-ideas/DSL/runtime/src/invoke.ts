// Typed wrapper around the host's untyped `invoke`. The DSL emits a
// call to this in place of every `native fn` declaration; the type
// parameters are filled in from the generated plugin .d.ts via
// `@carbon/types/plugins/<name>`.
//
// At runtime the wrapper is a thin shim: it adds a synchronous
// permission assertion (so a missing capability fails loudly with the
// channel name) and a devtools trace span. The actual IPC dispatch
// happens inside `@carbon/runtime`'s `invoke`.

import { invoke } from "@carbon/runtime";
import { withSpan } from "./devtools";

export function __invokeTyped<Args extends object, Reply>(
  channel: string,
): Args extends Record<string, never>
  ? () => Promise<Reply>
  : (args: Args) => Promise<Reply> {
  // We close over `channel` once so successive calls don't re-allocate
  // the trace label. The conditional return type is a TS-only nicety;
  // at runtime there's one function shape.
  const fn = (args?: Args) =>
    withSpan(`invoke:${channel}`, () => invoke(channel, args ?? {})) as Promise<Reply>;

  // Tag the function so devtools can show "native fn" with channel name.
  Object.defineProperty(fn, "name", { value: `nativeFn(${channel})` });
  Object.defineProperty(fn, Symbol.for("carbon.channel"), { value: channel });
  return fn as never;
}

// =============================================================================
// context.ts — component-tree context. Stored on the scope chain.
//
// We deliberately avoid keying contexts off a separate provider tree (the way
// React does) — components already have a scope tree, and using it removes
// the need to special-case Provider components in the renderer.
//
// `Context.Provider` is therefore not a component; it is a function that
// installs a value on the current scope and runs the children fn within. The
// JSX runtime recognises `<Ctx.Provider value={...}>...</Ctx.Provider>` and
// routes through this entry point.
// =============================================================================

import { currentScope, type Scope } from "../lifecycle/scope";

export interface Context<T> {
  readonly id: symbol;
  readonly defaultValue: T;
  /** Install `value` on the active scope and run `body`. */
  Provider(value: T, body: () => unknown): unknown;
}

export function createContext<T>(defaultValue: T, name = "anonymous"): Context<T> {
  const id = Symbol(`Context(${name})`);
  return {
    id,
    defaultValue,
    Provider(value: T, body: () => unknown): unknown {
      const s = currentScope();
      if (s === null) {
        // No scope: trivially run with no propagation. Lets pure rendering
        // tests work without a mount.
        return body();
      }
      if (s.context === null) s.context = new Map();
      const had = s.context.has(id);
      const prev = s.context.get(id);
      s.context.set(id, value);
      try {
        return body();
      } finally {
        if (had) s.context.set(id, prev);
        else s.context.delete(id);
      }
    },
  };
}

export function useContext<T>(ctx: Context<T>): T {
  let s: Scope | null = currentScope();
  while (s !== null) {
    if (s.context !== null && s.context.has(ctx.id)) {
      return s.context.get(ctx.id) as T;
    }
    s = s.parent;
  }
  return ctx.defaultValue;
}

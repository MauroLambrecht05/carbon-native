// =============================================================================
// control-flow.ts — Show / For / Index / Match.
//
// All conditional and list rendering goes through these components, never
// through if-statements in user JSX bodies (Char's body runs once at mount —
// a bare ternary becomes a static choice). This is the same constraint Solid
// has, with the same set of helpers.
//
// Implementation notes:
//
// `Show` opens a scope per branch. When the predicate flips, we dispose the
// scope (which destroys the branch's nodes and effects) and rebuild the new
// branch in a fresh scope.
//
// `For` is keyed reconciliation. Each item gets its own scope. We diff the
// current keys against the next keys with a small two-pass algorithm:
//   pass 1: detect identical prefixes/suffixes (the common no-op case);
//   pass 2: keyed swap of the middle.
// Items keep their identity across re-orders, which means their child
// effects (and any captured state) survive — same model as Solid's For.
//
// `Index` is the position-keyed variant. Items reuse positions; their
// inner data signal updates rather than the item itself being recreated.
// Use Index when items are interchangeable (e.g. virtual lists) and For
// when items have stable identity (e.g. todo list).
//
// `Match` / `Switch` is sugar over chained Show.
// =============================================================================

import { effect } from "../reactivity/signal";
import { createScope, runWithScope, type Scope } from "../lifecycle/scope";
import { signal } from "../reactivity/signal";
import { untrack } from "../reactivity/internals";
import type { Node } from "../types";
import { ViewNode } from "../renderer/scene-graph";

/** A "slot" container — invisible View we use to host dynamic children
 *  without inheriting from any user component. */
function slot(): ViewNode {
  const v = ViewNode.create();
  // Mark the slot as layout-passthrough. The engine recognises this style
  // hint and lets the parent's flex algorithm see the children directly.
  v.setStyle("__slot", true);
  return v;
}

// -- Show ---------------------------------------------------------------------

export function Show<T>(props: {
  when: T | (() => T);
  fallback?: Node | (() => Node);
  children: Node | (() => Node);
}): Node {
  const host = slot();
  const when = typeof props.when === "function" ? (props.when as () => T) : () => props.when as T;
  let currentScope: Scope | null = null;
  let currentNode: Node | null = null;
  let currentTruthy: boolean | null = null;
  effect(() => {
    const v = when();
    const truthy = !!v;
    if (truthy === currentTruthy) return; // no branch flip
    currentTruthy = truthy;
    if (currentScope !== null) {
      if (currentNode) host.removeChild(currentNode);
      currentScope.dispose();
      currentScope = null;
      currentNode = null;
    }
    const branch: Node | (() => Node) | undefined = truthy ? props.children : props.fallback;
    if (branch == null) return;
    const s = createScope("component");
    currentScope = s;
    const n = runWithScope(s, () =>
      typeof branch === "function" ? (branch as () => Node)() : (branch as Node),
    );
    currentNode = n;
    host.appendChild(n);
  });
  return host;
}

// -- For ----------------------------------------------------------------------

export function For<T>(props: {
  each: ReadonlyArray<T> | (() => ReadonlyArray<T>);
  fallback?: Node | (() => Node);
  /** Key extractor. Default Object.is identity — works for stable refs
   *  (e.g. immutable rows from a store) but breaks for plain re-creations. */
  by?: (item: T, index: number) => unknown;
  children: (item: T, index: () => number) => Node;
}): Node {
  const host = slot();
  const each = typeof props.each === "function" ? (props.each as () => ReadonlyArray<T>) : () => props.each as ReadonlyArray<T>;
  const keyFn = props.by ?? ((item: T) => item);

  type Entry = {
    key: unknown;
    item: T;
    indexSig: ReturnType<typeof signal<number>>;
    scope: Scope;
    node: Node;
  };
  let entries: Entry[] = [];
  let fallbackScope: Scope | null = null;
  let fallbackNode: Node | null = null;

  const removeFallback = () => {
    if (fallbackScope) {
      if (fallbackNode) host.removeChild(fallbackNode);
      fallbackScope.dispose();
      fallbackScope = null;
      fallbackNode = null;
    }
  };
  const showFallback = () => {
    if (props.fallback == null || fallbackScope) return;
    const s = createScope("component");
    fallbackScope = s;
    const n = runWithScope(s, () =>
      typeof props.fallback === "function" ? (props.fallback as () => Node)() : (props.fallback as Node),
    );
    fallbackNode = n;
    host.appendChild(n);
  };

  effect(() => {
    const list = each();
    const next = list ?? [];
    if (next.length === 0) {
      // Tear down all entries; show fallback.
      for (const e of entries) {
        host.removeChild(e.node);
        e.scope.dispose();
      }
      entries = [];
      showFallback();
      return;
    }
    removeFallback();

    // Build key->entry index for the current list.
    const oldByKey = new Map<unknown, Entry>();
    for (const e of entries) oldByKey.set(e.key, e);

    const newEntries: Entry[] = new Array(next.length);
    const usedOld = new Set<Entry>();

    for (let i = 0; i < next.length; i++) {
      const item = next[i];
      const key = untrack(() => keyFn(item, i));
      const existing = oldByKey.get(key);
      if (existing && !usedOld.has(existing)) {
        existing.item = item;
        existing.indexSig.set(i);
        usedOld.add(existing);
        newEntries[i] = existing;
      } else {
        const idxSig = signal(i);
        const s = createScope("component");
        const node = runWithScope(s, () =>
          props.children(item, () => idxSig()),
        );
        newEntries[i] = { key, item, indexSig: idxSig, scope: s, node };
      }
    }

    // Detach unused old entries.
    for (const e of entries) {
      if (!usedOld.has(e)) {
        host.removeChild(e.node);
        e.scope.dispose();
      }
    }

    // Re-order in the host. We build a position list and call insertBefore
    // for entries whose neighbour changed — minimal moves, similar to the
    // children-keyed-LIS approach. For simplicity and given list sizes are
    // typically <1k, we use a naive sequential append based on the new
    // order; the engine's appendChild detaches first if already present.
    for (let i = 0; i < newEntries.length; i++) {
      host.appendChild(newEntries[i].node);
    }
    entries = newEntries;
  });
  return host;
}

// -- Index --------------------------------------------------------------------

export function Index<T>(props: {
  each: ReadonlyArray<T> | (() => ReadonlyArray<T>);
  fallback?: Node | (() => Node);
  children: (item: () => T, index: number) => Node;
}): Node {
  const host = slot();
  const each = typeof props.each === "function" ? (props.each as () => ReadonlyArray<T>) : () => props.each as ReadonlyArray<T>;
  type Entry = { sig: ReturnType<typeof signal<T>>; scope: Scope; node: Node };
  let entries: Entry[] = [];

  effect(() => {
    const list = each() ?? [];
    // Keep positions; just update item signals or grow/shrink the list.
    const n = list.length;
    if (n > entries.length) {
      for (let i = entries.length; i < n; i++) {
        const sig = signal<T>(list[i]);
        const s = createScope("component");
        const node = runWithScope(s, () => props.children(() => sig(), i));
        host.appendChild(node);
        entries.push({ sig, scope: s, node });
      }
    } else if (n < entries.length) {
      for (let i = entries.length - 1; i >= n; i--) {
        host.removeChild(entries[i].node);
        entries[i].scope.dispose();
      }
      entries.length = n;
    }
    for (let i = 0; i < n; i++) entries[i].sig.set(list[i]);

    if (n === 0 && props.fallback != null) {
      const s = createScope("component");
      const fb = runWithScope(s, () =>
        typeof props.fallback === "function" ? (props.fallback as () => Node)() : (props.fallback as Node),
      );
      host.appendChild(fb);
      entries.push({ sig: signal(undefined as unknown as T), scope: s, node: fb });
    }
  });

  return host;
}

// -- Switch / Match -----------------------------------------------------------

export interface MatchProps<T> {
  when: T | (() => T);
  children: (value: NonNullable<T>) => Node;
}

/** A `<Match>` is just a marker for a `<Switch>`. Used as a child of Switch. */
export function Match<T>(props: MatchProps<T>): unknown {
  return props; // returned as-is; Switch reads it
}

export function Switch(props: {
  fallback?: Node | (() => Node);
  children: ReadonlyArray<MatchProps<unknown>> | MatchProps<unknown>;
}): Node {
  const matches = Array.isArray(props.children) ? props.children : [props.children];
  return Show({
    when: () => {
      for (const m of matches) {
        const v = typeof m.when === "function" ? (m.when as () => unknown)() : m.when;
        if (v) return { match: m, value: v };
      }
      return null;
    },
    fallback: props.fallback,
    children: () => {
      // Re-evaluate to render the active match. Reading `when` again is
      // fine — we are inside the same effect Show opened.
      for (const m of matches) {
        const v = typeof m.when === "function" ? (m.when as () => unknown)() : m.when;
        if (v) return m.children(v as NonNullable<unknown>);
      }
      throw new Error("Switch fallthrough — should be unreachable.");
    },
  });
}

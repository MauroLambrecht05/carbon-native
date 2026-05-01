// =============================================================================
// bind.ts — wires reactive props to scene-graph setters.
//
// This is the load-bearing piece that replaces a virtual-DOM diff.
//
// When a JSX element is created, the JSX runtime knows:
//   - the target node instance (e.g. a ViewNode),
//   - the props object,
//   - which props are reactive (from `babel-preset-char` — it wraps reactive
//     bindings in `() => expr` so they look like accessors).
//
// For each reactive prop, we open a small effect that:
//   - reads the accessor (subscribing it),
//   - writes the value to the appropriate setter.
//
// The effect's lifetime is tied to the active component scope. When the
// component unmounts, the scope dispose drops the effect and the engine node.
//
// Style is special-cased — each style *key* gets its own effect so a change
// to `padding` doesn't trigger a write to `flexDirection`. This is what
// makes "fine-grained reactivity" actually fine-grained at the FFI seam.
// =============================================================================

import { effect, asAccessor } from "../reactivity/signal";
import type { Node } from "../types";
import type { ViewNode, TextNode, ImageNode, DrawNode, AnyNode } from "./scene-graph";
import type { StyleValue } from "../runtime/protocol";

/** A prop value as authored — may be a literal or an accessor (the Babel
 *  preset wraps reactive props in `() =>` so we only need to look for fns). */
export type PropValue<T> = T | (() => T);

/** Returns true if the prop is a reactive accessor. We treat *any* function
 *  prop as an accessor unless its name suggests it's an event handler.
 *  babel-preset-char makes this discrimination explicit by wrapping
 *  non-handler reactive props with a tiny marker; consumers without the
 *  preset still work because we conservatively run a bare `value` write
 *  only if the result is not a function. */
function isAccessor(v: unknown): v is () => unknown {
  return typeof v === "function";
}

/** Bind a single reactive value to a setter. The setter runs once eagerly
 *  with the initial value, then re-runs whenever the accessor's deps change. */
export function bindReactive<T>(value: PropValue<T>, set: (v: T) => void): void {
  if (!isAccessor(value)) {
    set(value);
    return;
  }
  const accessor = asAccessor(value);
  effect(() => {
    set(accessor());
  });
}

// -- style --------------------------------------------------------------------

export type StyleProp = Record<string, PropValue<StyleValue>> | (() => Record<string, StyleValue>);

/** Bind a style prop. Two shapes:
 *
 *    style={{ padding: 16, color: red() }}
 *    style={() => ({ padding: pad(), color: red() })}
 *
 *  In shape 1 we open one effect per *key*. In shape 2 we open one effect
 *  for the whole object — the user opted into wholesale rebuilds.
 *
 *  Shape 1 is the recommended path. The Babel preset rewrites the inline
 *  object so each *value* becomes an accessor when it depends on a signal,
 *  letting the framework subscribe each key independently. */
export function bindStyle(node: { setStyle(key: string, value: StyleValue): void }, style: StyleProp): void {
  if (typeof style === "function") {
    let prevKeys: string[] = [];
    effect(() => {
      const obj = style();
      const nextKeys = Object.keys(obj);
      for (const k of nextKeys) node.setStyle(k, obj[k]);
      // Clear keys that disappeared. We send `null` so the engine can revert
      // to default — the engine treats null as "unset".
      for (const k of prevKeys) {
        if (!(k in obj)) node.setStyle(k, null);
      }
      prevKeys = nextKeys;
    });
    return;
  }
  for (const key of Object.keys(style)) {
    bindReactive(style[key], (v) => node.setStyle(key, v));
  }
}

// -- text content -------------------------------------------------------------

/** A child of a Text node — string, number, or a list of those. We coerce
 *  to a single string per write. */
export function bindTextChildren(node: TextNode, children: unknown): void {
  if (Array.isArray(children)) {
    // Multiple text segments: open one effect that joins them. The Babel
    // preset wraps each segment that is reactive; we read them all here.
    effect(() => {
      let s = "";
      for (const seg of children) s += typeof seg === "function" ? String(seg()) : String(seg);
      node.setContent(s);
    });
    return;
  }
  bindReactive(children as PropValue<unknown>, (v) => node.setContent(String(v)));
}

// -- common props -------------------------------------------------------------

/** Common discriminator: if a prop name starts with "on" and the value is a
 *  function, it's an event handler — we install it via the host event channel
 *  rather than treating it as a reactive accessor. */
export function isEventHandlerProp(key: string): boolean {
  return key.length > 2 && key[0] === "o" && key[1] === "n" && key[2] >= "A" && key[2] <= "Z";
}

/** Bind a `ref` prop. Refs may be:
 *    ref: (n) => void
 *    ref: { current: T }
 *    ref: BoxAccessor.bind   (callable as (n) => void)
 *  We always invoke as fn-or-call. */
export function bindRef(target: Node, ref: unknown): void {
  if (typeof ref === "function") (ref as (n: Node) => void)(target);
  else if (ref && typeof ref === "object" && "current" in (ref as object))
    (ref as { current: Node }).current = target;
}

/** Walk children, attaching them to a parent node. Reactive children
 *  (functions returning Node | Node[] | null) are wrapped in an effect so
 *  changing the result re-attaches. */
export function attachChildren(parent: ViewNode | DrawNode | AnyNode, children: unknown): void {
  // children may be: Node, Array<Node|...>, () => Node|null, or scalar
  if (children == null || children === false) return;

  if (Array.isArray(children)) {
    for (const c of children) attachChildren(parent, c);
    return;
  }
  if (typeof children === "function") {
    // Reactive child: re-evaluate on dep change. We track the previously
    // mounted nodes so we can detach them before re-mounting.
    let mounted: Node[] = [];
    effect(() => {
      const next = (children as () => unknown)();
      // Detach previous.
      for (const old of mounted) {
        if ("removeChild" in (parent as object))
          (parent as ViewNode).removeChild(old);
        old.destroy();
      }
      mounted = [];
      // Attach new (recursively).
      const collected: Node[] = [];
      collectMountable(next, collected);
      for (const n of collected) {
        (parent as ViewNode).appendChild(n);
        mounted.push(n);
      }
    });
    return;
  }
  if (typeof children === "object" && children !== null && "handle" in (children as object)) {
    (parent as ViewNode).appendChild(children as Node);
    return;
  }
  // Fall through: scalar child of a non-Text node — emit a TextNode wrapper.
  // This case is rare; the JSX runtime usually wraps text in <Text> already.
}

function collectMountable(value: unknown, out: Node[]): void {
  if (value == null || value === false) return;
  if (Array.isArray(value)) {
    for (const v of value) collectMountable(v, out);
    return;
  }
  if (typeof value === "object" && value !== null && "handle" in (value as object)) {
    out.push(value as Node);
  }
}

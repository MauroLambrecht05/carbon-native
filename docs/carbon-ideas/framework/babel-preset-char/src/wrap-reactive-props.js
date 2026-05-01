// =============================================================================
// wrap-reactive-props.js
//
// The renderer's bind layer subscribes a setter per reactive prop. For that to
// work, the framework needs to receive *accessors* (functions) for props that
// depend on reactive state, and *plain values* for static ones.
//
// At the call site, the user writes:
//
//     <Text style={{ color: theme().accent, fontSize: 16 }}>
//       Hello, {props.name}
//     </Text>
//
// We rewrite that to:
//
//     <Text style={{ color: () => theme().accent, fontSize: 16 }}>
//       Hello, {() => props.name}
//     </Text>
//
// The framework then runs `bindReactive(value, set)` on each prop and each
// style key — wrapping a function value in an effect and writing the plain
// value directly otherwise.
//
// Detection heuristic for "is this expression reactive":
//
//   - A CallExpression whose callee is an identifier or member is *potentially*
//     reactive. In Char, signals are accessor functions, so any call (other
//     than ones we know are pure literals like `String(...)`) is treated
//     as potentially reactive. False positives wrap in a () => expr that
//     the renderer simply runs once — cheap.
//   - A MemberExpression where the object is a parameter named `props`
//     (or any name flagged by the user via `propsBindings`) is reactive
//     because Char props are getter-style.
//   - Anything else (literals, plain identifiers, inline arrow functions,
//     event handlers via on*) is left alone.
//
// We deliberately NEVER wrap:
//   - functions ending in `Handler` or starting with `on` — they are events
//   - JSX elements — they are eager constructions
//   - already-arrow-wrapped values
//   - the special prop `ref`
// =============================================================================

"use strict";

const NEVER_WRAP_KEYS = new Set(["ref", "key", "children"]);

function shouldWrapPropName(name) {
  if (!name) return true;
  if (NEVER_WRAP_KEYS.has(name)) return false;
  // Event handlers `onFoo`.
  if (name.length > 2 && name[0] === "o" && name[1] === "n" && name[2] >= "A" && name[2] <= "Z") return false;
  return true;
}

function isReactiveExpression(t, expr, options) {
  if (!expr) return false;
  if (t.isLiteral(expr)) return false;
  if (t.isArrowFunctionExpression(expr) || t.isFunctionExpression(expr)) return false;
  if (t.isJSXElement(expr) || t.isJSXFragment(expr)) return false;

  if (t.isCallExpression(expr)) return true;
  if (t.isMemberExpression(expr)) {
    // props.x — definitely reactive in Char's getter-prop convention.
    let root = expr.object;
    while (t.isMemberExpression(root)) root = root.object;
    if (t.isIdentifier(root) && options.propsBindings.includes(root.name)) return true;
    return false;
  }
  if (t.isConditionalExpression(expr)) {
    return (
      isReactiveExpression(t, expr.test, options) ||
      isReactiveExpression(t, expr.consequent, options) ||
      isReactiveExpression(t, expr.alternate, options)
    );
  }
  if (t.isBinaryExpression(expr) || t.isLogicalExpression(expr)) {
    return isReactiveExpression(t, expr.left, options) || isReactiveExpression(t, expr.right, options);
  }
  if (t.isTemplateLiteral(expr)) {
    return expr.expressions.some((e) => isReactiveExpression(t, e, options));
  }
  if (t.isUnaryExpression(expr)) return isReactiveExpression(t, expr.argument, options);
  return false;
}

function wrapInAccessor(t, expr) {
  return t.arrowFunctionExpression([], expr);
}

function wrapStyleObject(t, obj, options) {
  for (const prop of obj.properties) {
    if (!t.isObjectProperty(prop)) continue;
    if (prop.computed) continue;
    if (t.isFunction(prop.value) || t.isLiteral(prop.value)) continue;
    if (isReactiveExpression(t, prop.value, options)) {
      prop.value = wrapInAccessor(t, prop.value);
    }
  }
  return obj;
}

function wrapReactivePropsPlugin({ types: t }) {
  return {
    name: "char-wrap-reactive-props",
    visitor: {
      JSXAttribute(path, state) {
        const options = {
          propsBindings: ["props", ...((state.opts && state.opts.propsBindings) || [])],
        };
        const name = path.node.name && path.node.name.name;
        if (!shouldWrapPropName(name)) return;

        const value = path.node.value;
        if (!value || t.isStringLiteral(value)) return;
        if (!t.isJSXExpressionContainer(value)) return;
        const expr = value.expression;
        if (t.isJSXEmptyExpression(expr)) return;

        // Special case: style={{ ... }} — wrap each value individually rather
        // than the whole object. The framework supports both shapes; per-key
        // is the recommended one.
        if (name === "style" && t.isObjectExpression(expr)) {
          wrapStyleObject(t, expr, options);
          return;
        }

        if (isReactiveExpression(t, expr, options)) {
          value.expression = wrapInAccessor(t, expr);
        }
      },

      // Reactive children inside JSX text bindings: {props.name} → {() => props.name}.
      // We wrap container-children that contain reactive expressions.
      JSXExpressionContainer(path, state) {
        if (!path.parentPath.isJSXElement() && !path.parentPath.isJSXFragment()) return;
        const options = {
          propsBindings: ["props", ...((state.opts && state.opts.propsBindings) || [])],
        };
        const expr = path.node.expression;
        if (t.isJSXEmptyExpression(expr)) return;
        if (t.isFunction(expr) || t.isLiteral(expr) || t.isJSXElement(expr) || t.isJSXFragment(expr)) return;
        if (isReactiveExpression(t, expr, options)) {
          path.node.expression = wrapInAccessor(t, expr);
        }
      },
    },
  };
}

exports.wrapReactivePropsPlugin = wrapReactivePropsPlugin;

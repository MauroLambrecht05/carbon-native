// =============================================================================
// babel-preset-char — Babel preset for Char (@carbon/char).
//
// Pass order matters. Within this preset we want, in order from input to
// output:
//
//   1. wrap-reactive-props : detect prop values that read from a signal and
//                            wrap them in `() => expr` so the renderer's
//                            bind layer can subscribe per-prop.
//   2. transform-jsx       : standard JSX -> jsx() calls, configured to
//                            import from "@carbon/char/jsx-runtime".
//
// We do NOT swallow `<Show>` / `<For>` etc. — those are runtime components,
// the JSX transform happens to produce calls that exactly match their
// signatures. The wrap-reactive-props pass treats their `when` / `each` /
// `children` props with the same accessor-wrapping rules as any other prop.
//
// This preset is meant to run AFTER:
//   @babel/preset-typescript     (we operate on AST that has no TS syntax)
//   @carbon/dsl-babel            (DSL constructs are already lowered to runtime calls)
// and BEFORE:
//   @babel/preset-env            (we still want JSX as XML when this preset runs)
//
// See framework/docs/13-babel-preset.md for the full pipeline diagram.
// =============================================================================

"use strict";

const declare = require("@babel/helper-plugin-utils").declare;
const transformJsx = require("@babel/plugin-transform-react-jsx").default;
const { wrapReactivePropsPlugin } = require("./wrap-reactive-props.js");

module.exports = declare((api, opts = {}) => {
  api.assertVersion(7);

  // The DSL preprocesses some constructs at the parser stage (see DSL/docs/02);
  // by the time we run, every input is plain TSX with the DSL constructs
  // already lowered to runtime imports. We therefore configure the JSX
  // transform with our import source, plus a `pragmaFrag` for fragments.
  const importSource = opts.importSource || "@carbon/char";
  const development = !!opts.development;

  return {
    plugins: [
      // 1. Wrap reactive prop values.
      [wrapReactivePropsPlugin, opts.reactive || {}],
      // 2. Standard JSX transform aimed at @carbon/char/jsx-runtime.
      [
        transformJsx,
        {
          runtime: "automatic",
          importSource,
          development,
          throwIfNamespace: false,
        },
      ],
    ],
  };
});

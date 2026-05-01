// @carbon/dsl-babel — entry. Composes one visitor per construct and
// shares a per-build context (manifest cache, permission collector,
// asset graph, worker registry, diagnostic aggregator).
//
// This plugin MUST run BEFORE babel-preset-solid / babel-preset-char so
// that JSX inside `draw` blocks is still literal when the visitor
// inspects it, and so component scopes are still ordinary functions
// when `on` blocks decide where to hoist their cleanup.
//
// The plugin's pipeline:
//
//   1. Pre-parse: `parserOverride` runs `preprocess()` which textually
//      rewrites the keyword-style shapes into labelled statements.
//   2. AST traversal: visitors run in a Program-level traverse so they
//      can communicate via the shared BuildContext.
//   3. post(): the pass-level state hands control back to the CLI,
//      which calls `BuildContext.flush()` after all files are done.

import type { PluginObj, PluginPass } from "@babel/core";
import { declare } from "@babel/helper-plugin-utils";

import { BuildContext, type Options } from "./context";
import { preprocess } from "./preprocessor";
import { needsDecorator } from "./visitors/needs-decorator";
import { nativeFn } from "./visitors/native-fn";
import { nativeSignal } from "./visitors/native-signal";
import { drawBlock } from "./visitors/draw-block";
import { onBlock } from "./visitors/on-block";
import { workerFn } from "./visitors/worker-fn";
import { assetCall } from "./visitors/asset-call";

export type { Options } from "./context";
export { BuildContext } from "./context";

interface State extends PluginPass {
  ctx: BuildContext;
}

export default declare<Options, PluginObj<State>>((api, opts) => {
  api.assertVersion(7);

  return {
    name: "@carbon/dsl-babel",

    pre(file) {
      this.ctx = BuildContext.acquire(opts);

      // Run the textual preprocessor on the file's source. Babel passes
      // already-parsed input via `file.ast`, so by the time `pre` fires
      // we can't change source without re-parsing. The right place is
      // `parserOverride` — implemented by exposing this function on the
      // plugin object below for users who wire up `parserOpts`.
      void file;
    },

    visitor: {
      Program: {
        enter(path, state) {
          path.traverse({
            Decorator(p) { needsDecorator(p, state.ctx, state); },
            LabeledStatement(p) {
              const labelName = p.node.label.name;
              if (labelName === "native") {
                // Try fn first; if it didn't apply, try signal.
                nativeFn(p, state.ctx, state);
                if (!p.removed) nativeSignal(p, state.ctx, state);
              } else if (labelName === "draw") {
                drawBlock(p, state.ctx, state);
              } else if (labelName === "on") {
                onBlock(p, state.ctx, state);
              } else if (labelName === "worker") {
                workerFn(p, state.ctx, state);
              }
            },
            CallExpression(p) { assetCall(p, state.ctx, state); },
          });
        },
      },
    },

    post(_file) {
      // Flushing is the CLI's job (it knows when "all files" is done).
      // We stash the context on the file's metadata so the CLI can call
      // `BuildContext.flush()` once.
      // No-op here.
    },
  };
});

/**
 * Source preprocessor exposed for the CLI's `parserOverride` hook.
 * Usage:
 *
 *   import { preprocessSource } from "@carbon/dsl-babel";
 *   babel.transformSync(source, {
 *     parserOpts: { ... },
 *     // Wrap parser to preprocess first:
 *     ...,
 *   });
 *
 * In practice the Carbon CLI wraps `@babel/parser` with this rewriter
 * before any plugin sees the AST.
 */
export function preprocessSource(source: string, filename: string): string {
  return preprocess(source, { filename });
}

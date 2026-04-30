// carbon-tailwind, exported as a `@babel/core` plugin (not a Vite plugin).
//
// Same logic as ./index.ts (see that file for the rationale + limits) but
// shaped for `transformSync(code, { plugins: [...] })` instead of Vite's
// transform hook. The CLI's bun-build pipeline uses this form.
//
// Returned plugin function follows the standard Babel plugin signature:
//   ({ types: t }) => ({ name, visitor: { JSXAttribute(path, state) {...} } })
// state.opts is whatever options got passed when registering the plugin.
import { resolveTailwindClass, type StyleProps } from "./classes";

export interface CarbonTailwindBabelOptions {
  /** Log to stderr when classes failed to resolve (helpful while expanding the table). */
  warnUnknown?: boolean;
}

export function carbonTailwindBabel({ types: t }: { types: any }) {
  function buildStyleObjectAst(props: StyleProps): any {
    return t.objectExpression(
      Object.entries(props).map(([key, value]) => {
        const keyNode = /^[a-zA-Z_$][\w$]*$/.test(key)
          ? t.identifier(key)
          : t.stringLiteral(key);
        const valueNode =
          typeof value === "number"
            ? t.numericLiteral(value)
            : t.stringLiteral(value);
        return t.objectProperty(keyNode, valueNode);
      }),
    );
  }

  return {
    name: "carbon-tailwind",
    visitor: {
      JSXAttribute(path: any, state: any) {
        const opts: CarbonTailwindBabelOptions = state.opts ?? {};
        const nameNode = path.node.name;
        if (!t.isJSXIdentifier(nameNode)) return;
        const attrName = nameNode.name;
        if (attrName !== "class" && attrName !== "className") return;

        // Only handle static string literals (same constraint as the Vite plugin).
        let raw: string | null = null;
        if (t.isStringLiteral(path.node.value)) {
          raw = path.node.value.value;
        } else if (
          t.isJSXExpressionContainer(path.node.value) &&
          t.isStringLiteral(path.node.value.expression)
        ) {
          raw = path.node.value.expression.value;
        }
        if (raw == null) return;

        const resolved: StyleProps = {};
        const unresolved: string[] = [];
        for (const cls of raw.split(/\s+/).filter(Boolean)) {
          const props = resolveTailwindClass(cls);
          if (props) Object.assign(resolved, props);
          else unresolved.push(cls);
        }
        if (Object.keys(resolved).length === 0) return;

        const styleObjAst = buildStyleObjectAst(resolved);
        const opening = path.parentPath.node;
        if (!t.isJSXOpeningElement(opening)) return;

        const existing = opening.attributes.find(
          (a: any) =>
            t.isJSXAttribute(a) &&
            t.isJSXIdentifier(a.name) &&
            a.name.name === "style",
        );

        if (existing && t.isJSXExpressionContainer(existing.value)) {
          const inlineExpr = existing.value.expression;
          if (t.isObjectExpression(inlineExpr)) {
            existing.value = t.jsxExpressionContainer(
              t.objectExpression([
                ...styleObjAst.properties,
                ...inlineExpr.properties,
              ]),
            );
          } else if (t.isExpression(inlineExpr)) {
            existing.value = t.jsxExpressionContainer(
              t.objectExpression([
                t.spreadElement(styleObjAst),
                t.spreadElement(inlineExpr),
              ]),
            );
          }
        } else {
          opening.attributes.push(
            t.jsxAttribute(
              t.jsxIdentifier("style"),
              t.jsxExpressionContainer(styleObjAst),
            ),
          );
        }

        if (unresolved.length > 0) {
          path.node.value = t.stringLiteral(unresolved.join(" "));
          if (opts.warnUnknown) {
            // eslint-disable-next-line no-console
            console.warn(
              `[carbon-tailwind] unknown classes in ${state.filename}: ${unresolved.join(" ")}`,
            );
          }
        } else {
          path.remove();
        }
      },
    },
  };
}

export default carbonTailwindBabel;

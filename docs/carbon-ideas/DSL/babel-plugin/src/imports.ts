// Per-file import injection. Each visitor calls `importHelper(state, name)`
// the first time it lowers a construct that needs a runtime symbol. The
// helper deduplicates across visits and chooses the right module
// specifier based on the configured runtime ("solid" or "char").

import * as t from "@babel/types";
import type { NodePath, PluginPass } from "@babel/core";
import type { BuildContext } from "./context";

type Helper =
  | "__invokeTyped"
  | "__drawList"
  | "__asset"
  | "__workerProxy"
  | "registerWorker"
  | "nativeSignal"
  | "listen"
  | "onCleanup"
  | "createSignal";

interface ImportPlan {
  source: string;
  /** If non-null, import as `import { local as imported }` */
  importedName: string;
}

function planFor(helper: Helper, runtime: "solid" | "char"): ImportPlan {
  // The plan table: where each helper comes from in each runtime.
  switch (helper) {
    case "__invokeTyped":
    case "__drawList":
    case "__asset":
    case "__workerProxy":
    case "registerWorker":
      return { source: "@carbon/dsl-runtime", importedName: helper };
    case "nativeSignal":
    case "listen":
      return runtime === "char"
        ? { source: "@carbon/char", importedName: helper }
        : { source: "@carbon/runtime", importedName: helper };
    case "onCleanup":
      return runtime === "char"
        ? { source: "@carbon/char", importedName: "onCleanup" }
        : { source: "solid-js", importedName: "onCleanup" };
    case "createSignal":
      return runtime === "char"
        ? { source: "@carbon/char", importedName: "signal" } // aliased
        : { source: "solid-js", importedName: "createSignal" };
  }
}

interface ImportState {
  /** local-name → ImportPlan, populated as we ensure each helper. */
  declared: Map<Helper, string>;
}

function getState(state: PluginPass): ImportState {
  const slot = (state as unknown as { __importState?: ImportState }).__importState;
  if (slot) return slot;
  const fresh: ImportState = { declared: new Map() };
  (state as unknown as { __importState?: ImportState }).__importState = fresh;
  return fresh;
}

/**
 * Ensure an import for `helper` exists at the top of the program; return
 * the local identifier the visitor should use.
 */
export function importHelper(
  programPath: NodePath<t.Program>,
  state: PluginPass,
  ctx: BuildContext,
  helper: Helper,
): t.Identifier {
  const st = getState(state);
  const cached = st.declared.get(helper);
  if (cached) return t.identifier(cached);

  const plan = planFor(helper, ctx.runtime);

  // Check whether the user already imports this exact name.
  let local = plan.importedName;
  let foundExisting = false;
  for (const node of programPath.node.body) {
    if (!t.isImportDeclaration(node)) continue;
    if (node.source.value !== plan.source) continue;
    for (const spec of node.specifiers) {
      if (
        t.isImportSpecifier(spec) &&
        t.isIdentifier(spec.imported) &&
        spec.imported.name === plan.importedName
      ) {
        local = spec.local.name;
        foundExisting = true;
        break;
      }
    }
    if (foundExisting) break;
  }

  if (!foundExisting) {
    // Pick a non-colliding local name.
    if (programPath.scope.hasBinding(local)) {
      local = programPath.scope.generateUid(plan.importedName);
    }
    const decl = t.importDeclaration(
      [t.importSpecifier(t.identifier(local), t.identifier(plan.importedName))],
      t.stringLiteral(plan.source),
    );
    // Insert after any existing imports, else at the top.
    const body = programPath.node.body;
    let insertIdx = 0;
    while (insertIdx < body.length && t.isImportDeclaration(body[insertIdx])) insertIdx++;
    body.splice(insertIdx, 0, decl);
    programPath.scope.registerBinding("module", programPath.get(`body.${insertIdx}`) as NodePath);
  }

  st.declared.set(helper, local);
  return t.identifier(local);
}

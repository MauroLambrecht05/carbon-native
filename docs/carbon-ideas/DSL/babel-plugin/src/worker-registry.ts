// Worker registry. Each `worker fn` declaration produces an entry here;
// the CLI's bundler reads the serialised form and emits side files.

import type * as t from "@babel/types";

export interface WorkerSpec {
  /** "<module-relative-path>#<fn-name>". */
  id: string;
  /** Project-relative POSIX path of the source module. */
  sourceFile: string;
  /** The function declaration to be moved to the side file. */
  declaration: t.FunctionDeclaration;
  /** Imports the body needs that must be re-emitted in the side file. */
  requiredImports: WorkerImport[];
  /** Async-ness; the proxy returns Promise either way but we surface it. */
  isAsync: boolean;
}

export interface WorkerImport {
  /** Module specifier, e.g. "./fft" or "@carbon/dsl-runtime/worker". */
  source: string;
  /** Imported names; "*" means default, "namespace:foo" means `* as foo`. */
  names: string[];
}

export class WorkerRegistry {
  private readonly byId = new Map<string, WorkerSpec>();

  add(spec: WorkerSpec): void {
    if (this.byId.has(spec.id)) {
      // Duplicate id within one build is WRK004 — caller has already
      // surfaced a diagnostic; we just last-write-wins so the registry
      // doesn't end up with stale state.
    }
    this.byId.set(spec.id, spec);
  }

  /**
   * Group registry entries by source file so the bundler emits one
   * `<file>.workers.ts` per source file.
   */
  groupBySourceFile(): Map<string, WorkerSpec[]> {
    const out = new Map<string, WorkerSpec[]>();
    for (const spec of this.byId.values()) {
      let bucket = out.get(spec.sourceFile);
      if (!bucket) out.set(spec.sourceFile, (bucket = []));
      bucket.push(spec);
    }
    return out;
  }

  serialise(): { version: number; workers: Array<{ id: string; sourceFile: string; isAsync: boolean }> } {
    return {
      version: 1,
      workers: [...this.byId.values()].map((s) => ({
        id: s.id,
        sourceFile: s.sourceFile,
        isAsync: s.isAsync,
      })),
    };
  }
}

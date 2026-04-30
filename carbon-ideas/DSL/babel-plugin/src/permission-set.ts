// Permission collector + normaliser. See docs/04-permissions.md for the
// grammar and conflict-resolution rules.

const KNOWN_CATEGORIES = new Set([
  "fs", "net", "shell", "clipboard", "notifications", "plugin",
]);

export interface PermissionSource {
  /** "direct" = `@needs(...)`; "implied" = pulled in from a plugin manifest. */
  kind: "direct" | "implied";
  via?: string;            // for "implied": the plugin name
  file?: string;           // for "direct": where the @needs lived
  line?: number;
  column?: number;
}

interface NormalisedPermission {
  category: string;
  subject: string;
  arg?: string;
  raw: string;
}

export class PermissionSet {
  private readonly entries = new Map<string, NormalisedPermission>();
  private readonly sources = new Map<string, PermissionSource[]>();
  private readonly customCategories: Set<string>;

  constructor(opts: { customCategories?: string[] } = {}) {
    this.customCategories = new Set(opts.customCategories ?? []);
  }

  /**
   * Add a permission. Returns the canonical form, or a string starting
   * with "!" to indicate a parse error (the caller turns this into a
   * diagnostic with proper location).
   */
  add(raw: string, source: PermissionSource): string {
    const norm = normalise(raw);
    if (norm.kind === "error") return `!${norm.message}`;
    const key = norm.value.raw;

    const cat = norm.value.category;
    if (!KNOWN_CATEGORIES.has(cat) && !this.customCategories.has(cat)) {
      return `!unknown permission category '${cat}' — known: ${[...KNOWN_CATEGORIES].sort().join(", ")}`;
    }

    if (!this.entries.has(key)) {
      this.entries.set(key, norm.value);
      this.sources.set(key, []);
    }
    this.sources.get(key)!.push(source);
    return key;
  }

  /** Effective set with strictly-subsumed entries collapsed. */
  effective(): string[] {
    const all = [...this.entries.values()];
    const wide = new Set<string>();
    for (const a of all) {
      for (const b of all) {
        if (a === b) continue;
        if (subsumes(a, b)) wide.add(b.raw);
      }
    }
    return all
      .filter((p) => !wide.has(p.raw))
      .map((p) => p.raw)
      .sort();
  }

  /** Full set (including subsumed entries) for the audit log. */
  all(): string[] {
    return [...this.entries.keys()].sort();
  }

  sourcesOf(key: string): PermissionSource[] {
    return this.sources.get(key) ?? [];
  }

  serialise(): {
    version: number;
    permissions: string[];
    effective: string[];
    sources: Record<string, PermissionSource[]>;
  } {
    const sources: Record<string, PermissionSource[]> = {};
    for (const [k, v] of this.sources) sources[k] = v;
    return {
      version: 1,
      permissions: this.all(),
      effective: this.effective(),
      sources,
    };
  }
}

type Parsed =
  | { kind: "ok"; value: NormalisedPermission }
  | { kind: "error"; message: string };

function normalise(raw: string): Parsed {
  if (typeof raw !== "string" || raw.length === 0) {
    return { kind: "error", message: "permission must be a non-empty string" };
  }
  // Reject double colons inside the category::subject delimiter, which is a
  // common typo (people writing event-channel form by mistake).
  if (/^[^:]+::/.test(raw)) {
    return { kind: "error", message: `permission '${raw}' — expected single ':' between category and subject` };
  }

  const parts = raw.split(":");
  if (parts.length < 2) {
    return { kind: "error", message: `permission '${raw}' — expected at least 'category:subject'` };
  }

  const category = parts[0]!.toLowerCase();
  const subject = parts[1]!;
  const arg = parts.length > 2 ? parts.slice(2).join(":") : undefined;

  // Trailing slash strip on URL/path args.
  const argTrimmed = arg ? arg.replace(/\/+$/, "") : undefined;
  const canonical = argTrimmed != null ? `${category}:${subject}:${argTrimmed}` : `${category}:${subject}`;

  return {
    kind: "ok",
    value: { category, subject, arg: argTrimmed, raw: canonical },
  };
}

/**
 * Does `a` strictly cover `b`? Used to collapse `fs:read:./assets` when
 * `fs:read:*` is also present.
 */
function subsumes(a: NormalisedPermission, b: NormalisedPermission): boolean {
  if (a.category !== b.category) return false;
  if (a.subject !== b.subject && a.subject !== "*") return false;
  if (a.arg === b.arg) return false; // not strict
  if (a.arg === undefined || a.arg === "*") return true;
  if (a.arg.endsWith("/*") && b.arg?.startsWith(a.arg.slice(0, -1))) return true;
  // Wildcard URL host match
  if (a.arg.includes("*") && b.arg) {
    const re = new RegExp("^" + a.arg.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*") + "$");
    return re.test(b.arg);
  }
  return false;
}

// Asset resolution + content hashing for `asset("./path")` calls.
// See docs/06-asset-pipeline.md for goals and bundle layout.

import { readFileSync, statSync, existsSync } from "node:fs";
import { dirname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { createHash } from "node:crypto";

export interface AssetEntry {
  hash: string;
  abspath: string;
  /** Project-relative POSIX path for the manifest. */
  manifestPath: string;
  size: number;
  mime: string;
  importedFrom: Set<string>;
}

export type ResolveResult =
  | { kind: "ok"; entry: AssetEntry }
  | { kind: "missing"; abspath: string }
  | { kind: "outside-project"; abspath: string }
  | { kind: "unsupported-mime"; abspath: string; sniffed: string | null };

const MAGIC: Array<[Uint8Array, string]> = [
  [bytes("89 50 4E 47"), "image/png"],
  [bytes("FF D8 FF"), "image/jpeg"],
  [bytes("47 49 46 38"), "image/gif"],
  [bytes("3C 73 76 67"), "image/svg+xml"],
  [bytes("3C 3F 78 6D 6C"), "image/svg+xml"],
  [bytes("00 01 00 00"), "font/ttf"],
  [bytes("4F 54 54 4F"), "font/otf"],
  [bytes("77 4F 46 32"), "font/woff2"],
];

const DEFAULT_ALLOWED_MIMES = new Set([
  "image/png", "image/jpeg", "image/gif", "image/webp", "image/svg+xml",
  "font/ttf", "font/otf", "font/woff2",
]);

export class AssetGraph {
  private readonly entries = new Map<string, AssetEntry>(); // by hash
  private readonly byAbspath = new Map<string, string>();   // abspath → hash
  readonly allowedMimes: Set<string>;

  constructor(
    readonly projectRoot: string,
    opts: { allowedMimes?: Iterable<string> } = {},
  ) {
    this.allowedMimes = new Set(opts.allowedMimes ?? DEFAULT_ALLOWED_MIMES);
  }

  /**
   * Resolve `relPath` against `fromFile`'s directory and return either a
   * canonical entry or a structured error. Side effect: on success, the
   * entry is recorded in the graph.
   */
  resolve(relPath: string, fromFile: string): ResolveResult {
    const fromDir = dirname(resolve(fromFile));
    const abspath = isAbsolute(relPath) ? relPath : resolve(fromDir, relPath);

    const projectAbs = resolve(this.projectRoot);
    const r = relative(projectAbs, abspath);
    if (r.startsWith("..") || isAbsolute(r)) {
      return { kind: "outside-project", abspath };
    }

    if (!existsSync(abspath)) return { kind: "missing", abspath };

    const cachedHash = this.byAbspath.get(abspath);
    if (cachedHash) {
      const entry = this.entries.get(cachedHash)!;
      entry.importedFrom.add(fromFile);
      return { kind: "ok", entry };
    }

    const buf = readFileSync(abspath);
    const sniffed = sniffMime(buf);
    if (sniffed && !this.allowedMimes.has(sniffed)) {
      return { kind: "unsupported-mime", abspath, sniffed };
    }
    if (!sniffed) {
      // Fall back to extension-based guess for the MIME table; reject if
      // we still don't recognise it.
      const ext = abspath.slice(abspath.lastIndexOf(".") + 1).toLowerCase();
      const extMime = EXT_TO_MIME[ext];
      if (!extMime || !this.allowedMimes.has(extMime)) {
        return { kind: "unsupported-mime", abspath, sniffed: null };
      }
    }

    const mime = sniffed ?? EXT_TO_MIME[abspath.slice(abspath.lastIndexOf(".") + 1).toLowerCase()] ?? "application/octet-stream";
    const hash = blake3Like(buf);
    const manifestPath = `assets/${hash}${extOf(abspath)}`;

    const entry: AssetEntry = {
      hash,
      abspath,
      manifestPath,
      size: statSync(abspath).size,
      mime,
      importedFrom: new Set([fromFile]),
    };

    this.entries.set(hash, entry);
    this.byAbspath.set(abspath, hash);
    return { kind: "ok", entry };
  }

  serialise(): {
    version: number;
    entries: Record<string, {
      path: string;
      size: number;
      mime: string;
      originalPath: string;
    }>;
  } {
    const out: Record<string, { path: string; size: number; mime: string; originalPath: string }> = {};
    for (const [hash, e] of this.entries) {
      const original = relative(this.projectRoot, e.abspath).split(sep).join("/");
      out[hash] = {
        path: e.manifestPath,
        size: e.size,
        mime: e.mime,
        originalPath: original,
      };
    }
    return { version: 1, entries: out };
  }
}

function sniffMime(buf: Uint8Array): string | null {
  for (const [magic, mime] of MAGIC) {
    if (startsWith(buf, magic)) return mime;
  }
  // RIFF...WEBP check at offset 8 because of variable RIFF len bytes.
  if (
    buf.length > 12 &&
    buf[0] === 0x52 && buf[1] === 0x49 && buf[2] === 0x46 && buf[3] === 0x46 &&
    buf[8] === 0x57 && buf[9] === 0x45 && buf[10] === 0x42 && buf[11] === 0x50
  ) return "image/webp";
  return null;
}

function startsWith(buf: Uint8Array, prefix: Uint8Array): boolean {
  if (buf.length < prefix.length) return false;
  for (let i = 0; i < prefix.length; i++) if (buf[i] !== prefix[i]) return false;
  return true;
}

function bytes(spec: string): Uint8Array {
  return Uint8Array.from(spec.split(/\s+/).map((h) => parseInt(h, 16)));
}

const EXT_TO_MIME: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg", jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  svg: "image/svg+xml",
  ttf: "font/ttf", otf: "font/otf", woff2: "font/woff2",
};

function extOf(p: string): string {
  const i = p.lastIndexOf(".");
  return i === -1 ? "" : p.slice(i);
}

/**
 * Real BLAKE3 wants a small native dep; for the canonical hash we use
 * SHA-256 truncated to 16 hex chars. Truncated SHA-256 has fine
 * collision resistance for bundle sizes (<10⁹ entries) and matches the
 * 16-char field width specified in docs/06-asset-pipeline.md.
 *
 * If the project later wires in a real BLAKE3 binding the function body
 * swaps out without changing the field width.
 */
function blake3Like(buf: Uint8Array): string {
  return createHash("sha256").update(buf).digest("hex").slice(0, 16);
}

export { sniffMime };

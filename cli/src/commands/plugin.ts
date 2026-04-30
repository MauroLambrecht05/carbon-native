// `carbon plugin <subcommand>` — TypeScript mirror of the Rust CLI's
// plugin command. The two paths are intentionally byte-equivalent for the
// scaffolds they produce; this wrapper exists so users who invoke the
// CLI via `bun cli/src/index.ts` (no compiled rust binary on PATH) get
// the same behavior.
//
// Subcommands:
//   carbon plugin new <name> [--lang rust|zig]
//   carbon plugin build [--release]
//   carbon plugin install [name]
//   carbon plugin list
//   carbon plugin info <name>

import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, isAbsolute, join, relative, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { CARBON_ROOT } from "../paths.ts";
import { log, c } from "../log.ts";

// ── Templates loaded from the shared SDK directory ──────────────────────
// We deliberately read these from disk (rather than embed them as string
// literals) so the Rust and TypeScript paths can't drift. The Rust CLI
// uses include_str! to do the same thing — the source of truth lives in
// `packages/carbon-sdk/{rust,zig}/templates/plugin/`.

const SDK_ROOT = join(CARBON_ROOT, "packages", "carbon-sdk");

function loadTemplate(rel: string): string {
  return readFileSync(join(SDK_ROOT, rel), "utf8");
}

interface NewArgs {
  name?: string;
  lang: "rust" | "zig";
}

function parseNewArgs(rest: string[]): NewArgs {
  const out: NewArgs = { lang: "rust" };
  for (let i = 0; i < rest.length; i++) {
    const a = rest[i];
    if (a === "--lang" || a === "-l") {
      const v = rest[++i];
      if (v === "rust" || v === "rs") out.lang = "rust";
      else if (v === "zig") out.lang = "zig";
    } else if (a?.startsWith("--lang=")) {
      const v = a.slice("--lang=".length);
      if (v === "rust" || v === "rs") out.lang = "rust";
      else if (v === "zig") out.lang = "zig";
    } else if (!a.startsWith("-") && !out.name) {
      out.name = a;
    }
  }
  return out;
}

function slugify(s: string): string {
  let out = "";
  let lastDash = true;
  for (const ch of s) {
    if (/[A-Za-z0-9]/.test(ch)) { out += ch.toLowerCase(); lastDash = false; }
    else if (!lastDash) { out += "-"; lastDash = true; }
  }
  while (out.endsWith("-")) out = out.slice(0, -1);
  return out || "carbon-plugin";
}

function render(template: string, replacements: Record<string, string>): string {
  let out = template;
  for (const [k, v] of Object.entries(replacements)) {
    out = out.replaceAll(k, v);
  }
  return out;
}

function forwardSlashes(p: string): string {
  return p.replaceAll("\\", "/");
}

function relativeForward(from: string, to: string): string {
  const r = relative(from, to);
  return forwardSlashes(r || ".");
}

function findHostApp(): string | null {
  let cur = process.cwd();
  while (true) {
    if (existsSync(join(cur, "carbon.toml"))) return cur;
    const parent = dirname(cur);
    if (parent === cur) return null;
    cur = parent;
  }
}

// ── new ─────────────────────────────────────────────────────────────────

function cmdNew(rest: string[]): number {
  const args = parseNewArgs(rest);
  if (!args.name) {
    log.error("plugin new requires a name. Try: carbon plugin new my-thing");
    return 1;
  }
  const slug = slugify(args.name);
  const crateName = slug.replaceAll("-", "_");
  const cwd = process.cwd();
  const target = join(cwd, slug);
  if (existsSync(target)) {
    try {
      if (readdirSync(target).length > 0) {
        log.error(`${target} already exists and is not empty`);
        return 1;
      }
    } catch { /* ignore */ }
  }
  mkdirSync(join(target, "src"), { recursive: true });

  if (args.lang === "rust") {
    const sdkPath = relativeForward(target, join(SDK_ROOT, "rust"));
    const cargoToml = render(loadTemplate("rust/templates/plugin/Cargo.toml.tmpl"),
      { "@@NAME@@": slug, "@@SDK_PATH@@": sdkPath });
    const libRs = render(loadTemplate("rust/templates/plugin/src/lib.rs.tmpl"),
      { "@@NAME@@": crateName });
    const pluginToml = render(loadTemplate("rust/templates/plugin/carbon-plugin.toml.tmpl"),
      { "@@NAME@@": slug });
    writeFileSync(join(target, "Cargo.toml"), cargoToml);
    writeFileSync(join(target, "src", "lib.rs"), libRs);
    writeFileSync(join(target, "carbon-plugin.toml"), pluginToml);
  } else {
    const sdkPath = relativeForward(target, join(SDK_ROOT, "zig"));
    const buildZig = render(loadTemplate("zig/templates/plugin/build.zig.tmpl"),
      { "@@NAME@@": slug });
    const buildZon = render(loadTemplate("zig/templates/plugin/build.zig.zon.tmpl"),
      { "@@NAME@@": slug, "@@SDK_PATH@@": sdkPath });
    const mainZig = render(loadTemplate("zig/templates/plugin/src/main.zig.tmpl"),
      { "@@NAME@@": crateName });
    const pluginToml = render(loadTemplate("zig/templates/plugin/carbon-plugin.toml.tmpl"),
      { "@@NAME@@": slug });
    writeFileSync(join(target, "build.zig"), buildZig);
    writeFileSync(join(target, "build.zig.zon"), buildZon);
    writeFileSync(join(target, "src", "main.zig"), mainZig);
    writeFileSync(join(target, "carbon-plugin.toml"), pluginToml);
  }

  log.success(`${c.cyan(slug)} scaffolded at ${c.dim(forwardSlashes(target))}`);
  const next = args.lang === "rust"
    ? `cd ${slug} && carbon plugin build --release && carbon plugin install`
    : `cd ${slug} && zig build && carbon plugin install`;
  log.info(`${c.dim("next:")} ${next}`);
  return 0;
}

// ── build ───────────────────────────────────────────────────────────────

function cmdBuild(rest: string[]): number {
  const cwd = process.cwd();
  const release = rest.some((a) => a === "--release" || a === "-r");
  if (existsSync(join(cwd, "Cargo.toml"))) {
    const args = ["build", ...(release ? ["--release"] : [])];
    const r = spawnSync("cargo", args, { cwd, stdio: "inherit", shell: true });
    const code = r.status ?? 0;
    if (code === 0) log.success(`plugin built (${release ? "release" : "debug"})`);
    return code;
  }
  if (existsSync(join(cwd, "build.zig"))) {
    const args = ["build", ...(release ? ["-Doptimize=ReleaseFast"] : [])];
    const r = spawnSync("zig", args, { cwd, stdio: "inherit", shell: true });
    const code = r.status ?? 0;
    if (code === 0) log.success("plugin built (zig)");
    return code;
  }
  log.error(`no Cargo.toml or build.zig found in ${cwd}`);
  return 1;
}

// ── install ─────────────────────────────────────────────────────────────

function libFilename(name: string): string {
  const crate = name.replaceAll("-", "_");
  if (process.platform === "win32") return `${crate}.dll`;
  if (process.platform === "darwin") return `lib${crate}.dylib`;
  return `lib${crate}.so`;
}

function parseManifestKv(text: string): { name: string; language: string } {
  let name = "plugin";
  let language = "rust";
  for (const rawLine of text.split("\n")) {
    const line = rawLine.split("#")[0].trim();
    const eq = line.indexOf("=");
    if (eq < 0) continue;
    const k = line.slice(0, eq).trim();
    const v = line.slice(eq + 1).trim().replace(/^"|"$/g, "");
    if (k === "name") name = v;
    else if (k === "language") language = v;
  }
  return { name, language };
}

function locateBuiltArtifact(pluginDir: string): { path: string; name: string } {
  const manifestPath = join(pluginDir, "carbon-plugin.toml");
  let name: string;
  let language: string;
  if (existsSync(manifestPath)) {
    ({ name, language } = parseManifestKv(readFileSync(manifestPath, "utf8")));
  } else {
    name = pluginDir.split(/[\\/]/).filter(Boolean).pop() ?? "plugin";
    if (existsSync(join(pluginDir, "Cargo.toml"))) language = "rust";
    else if (existsSync(join(pluginDir, "build.zig"))) language = "zig";
    else throw new Error("no plugin manifest found and no recognizable build file");
  }
  const lib = libFilename(name);
  const candidates = language === "rust"
    ? [join(pluginDir, "target", "release", lib), join(pluginDir, "target", "debug", lib)]
    : [join(pluginDir, "zig-out", "lib", lib), join(pluginDir, "zig-out", "bin", lib)];
  for (const c of candidates) if (existsSync(c)) return { path: c, name };
  throw new Error(`no built artifact found for ${name}; tried: ${candidates.map(forwardSlashes).join(", ")}`);
}

function upsertPluginEntry(original: string, name: string, relPath: string): string {
  const keyLine = `${name} = "${relPath}"`;
  const lines = original.split("\n");
  let pluginsIdx = -1;
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].trim() === "[plugins]") { pluginsIdx = i; break; }
  }
  if (pluginsIdx >= 0) {
    let end = lines.length;
    for (let j = pluginsIdx + 1; j < lines.length; j++) {
      const t = lines[j].trim();
      if (t.startsWith("[") && t.endsWith("]")) { end = j; break; }
    }
    const prefix = `${name} =`;
    for (let j = pluginsIdx + 1; j < end; j++) {
      if (lines[j].trimStart().startsWith(prefix)) {
        lines[j] = keyLine;
        return lines.join("\n");
      }
    }
    lines.splice(end, 0, keyLine);
    return lines.join("\n");
  }
  let out = original;
  if (out && !out.endsWith("\n")) out += "\n";
  out += "\n[plugins]\n";
  out += keyLine + "\n";
  return out;
}

function cmdInstall(rest: string[]): number {
  const cwd = process.cwd();
  const positional = rest.find((a) => !a.startsWith("-"));
  const pluginDir = positional ? (isAbsolute(positional) ? positional : join(cwd, positional)) : cwd;

  let artifact: string, pluginName: string;
  try {
    const found = locateBuiltArtifact(pluginDir);
    artifact = found.path;
    pluginName = found.name;
  } catch (e: any) {
    log.error(e?.message ?? String(e));
    return 1;
  }

  const host = findHostApp();
  if (!host) {
    log.error(`no carbon.toml found from ${cwd} upward — install needs to know which app to install into`);
    return 1;
  }
  const pluginsDir = join(host, "plugins");
  mkdirSync(pluginsDir, { recursive: true });
  const dest = join(pluginsDir, artifact.split(/[\\/]/).pop()!);
  copyFileSync(artifact, dest);

  const tomlPath = join(host, "carbon.toml");
  const original = existsSync(tomlPath) ? readFileSync(tomlPath, "utf8") : "";
  const rel = `./plugins/${dest.split(/[\\/]/).pop()}`;
  writeFileSync(tomlPath, upsertPluginEntry(original, pluginName, rel));

  log.success(`${c.cyan(pluginName)} installed → ${c.dim(forwardSlashes(dest))}`);
  log.info(`${c.dim("·")} added [plugins] ${pluginName} = "${rel}" to ${forwardSlashes(tomlPath)}`);
  return 0;
}

// ── list / info ─────────────────────────────────────────────────────────

function readPluginsSection(tomlPath: string): Array<[string, string]> {
  if (!existsSync(tomlPath)) return [];
  const text = readFileSync(tomlPath, "utf8");
  const out: Array<[string, string]> = [];
  let inSection = false;
  for (const raw of text.split("\n")) {
    const t = raw.trim();
    if (t.startsWith("[") && t.endsWith("]")) {
      inSection = t === "[plugins]";
      continue;
    }
    if (!inSection) continue;
    const eq = t.indexOf("=");
    if (eq < 0) continue;
    const k = t.slice(0, eq).trim();
    const v = t.slice(eq + 1).trim().replace(/^"|"$/g, "");
    if (k && v && !k.startsWith("#")) out.push([k, v]);
  }
  return out;
}

function cmdList(_rest: string[]): number {
  const host = findHostApp();
  if (!host) {
    log.error("no carbon.toml found above CWD");
    return 1;
  }
  const plugins = readPluginsSection(join(host, "carbon.toml"));
  if (plugins.length === 0) {
    log.info(`no plugins installed in ${forwardSlashes(host)}`);
    return 0;
  }
  log.info(`plugins for ${forwardSlashes(host)}:`);
  for (const [name, p] of plugins) {
    const abs = join(host, p);
    const marker = existsSync(abs) ? "" : " (missing)";
    console.log(`  ${name} -> ${p}${marker}`);
  }
  return 0;
}

function cmdInfo(rest: string[]): number {
  const name = rest.find((a) => !a.startsWith("-"));
  if (!name) {
    log.error("info requires a plugin name");
    return 1;
  }
  const host = findHostApp();
  if (host) {
    const plugins = readPluginsSection(join(host, "carbon.toml"));
    const found = plugins.find(([n]) => n === name);
    if (found) {
      const abs = join(host, found[1]);
      console.log("[installed]");
      console.log(`  path: ${forwardSlashes(abs)}`);
      const sibling = join(dirname(abs), "carbon-plugin.toml");
      if (existsSync(sibling)) {
        console.log("---");
        console.log(readFileSync(sibling, "utf8"));
      }
      return 0;
    }
  }
  const manifest = join(process.cwd(), name, "carbon-plugin.toml");
  if (existsSync(manifest)) {
    console.log("[source]");
    console.log(`  path: ${forwardSlashes(manifest)}`);
    console.log("---");
    console.log(readFileSync(manifest, "utf8"));
    return 0;
  }
  log.error(`no plugin named ${name} found`);
  return 1;
}

// ── help / dispatch ─────────────────────────────────────────────────────

function printHelp(): void {
  console.log(
    "carbon plugin — manage native Carbon plugins\n\n" +
      "Usage:\n" +
      "  carbon plugin new <name> [--lang rust|zig]\n" +
      "  carbon plugin build [--release]\n" +
      "  carbon plugin install [name]\n" +
      "  carbon plugin list\n" +
      "  carbon plugin info <name>\n",
  );
}

export async function pluginCommand(rest: string[]): Promise<number> {
  const sub = rest[0];
  const tail = rest.slice(1);
  switch (sub) {
    case "new": return cmdNew(tail);
    case "build": return cmdBuild(tail);
    case "install": return cmdInstall(tail);
    case "list": return cmdList(tail);
    case "info": return cmdInfo(tail);
    case undefined:
    case "help":
    case "--help":
    case "-h":
      printHelp();
      return 0;
    default:
      log.error(`unknown plugin subcommand: ${sub}`);
      printHelp();
      return 1;
  }
}

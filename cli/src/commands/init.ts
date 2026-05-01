// `carbon init [name]` — scaffold a new project. TS mirror of the Rust
// CLI's init command (cli/rust/src/commands/init.rs). Both paths produce
// byte-identical output for the same input args.
//
// Presets are dependency+config stacks: blank, tailwind, three.
// See docs/INIT_PRESETS.md for details.
//
// Templates live as raw strings in this file so we don't need to ship a
// templates/ dir under cli/. The Rust CLI uses include_str! to do the same
// thing; format-equivalence is checked by the carbon init smoke test.

import { existsSync, mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { CARBON_ROOT } from "../paths.ts";
import { log, c } from "../log.ts";

type Preset = "blank" | "tailwind" | "three";

const CARBON_TOML_TMPL = `[app]
name = "@@NAME@@"
version = "0.1.0"
display_name = "@@DISPLAY@@"

[runtime]
backend = "mini"
# Pre-compile JS to lz4-compressed QuickJS bytecode at build time. Skips
# the parser at runtime. Set to false if you hit edge cases.
bytecode = true
`;

const PACKAGE_JSON_TMPL = `{
  "name": "@@NAME@@",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "dependencies": {
    "carbon-mini-runtime": "file:@@PACKAGES@@/mini-runtime",
    "solid-js": "^1.9.0"
  },
  "devDependencies": {
    "carbon-vite-plugin-tailwind": "file:@@PACKAGES@@/vite-plugin-tailwind",
    "carbon-vite-plugin-transforms": "file:@@PACKAGES@@/vite-plugin-carbon-transforms",
    "typescript": "^5.6.0"
  }
}
`;

const COUNTER_TSX = `// counter.tsx — your starting point. Edit and \`carbon dev\` will hot-reload
// while preserving Solid signal values.

import { mount, createPersistentSignal } from "carbon-mini-runtime";

function Counter() {
  // createPersistentSignal: value survives \`carbon dev\` HMR reloads.
  // Edit any text/styling in this file, save, and the count stays put.
  const [count, setCount] = createPersistentSignal("counter.count", 0);

  return (
    <view class="p-6 gap-3 flex flex-col bg-white">
      <text class="text-2xl text-gray-900">@@DISPLAY@@</text>
      <text class="text-lg text-gray-700">Count: {count()}</text>
      <view
        class="p-3 bg-blue-500 rounded-md"
        style={{ width: 180, height: 40 }}
        onClick={() => setCount((c) => c + 1)}
      >
        <text class="text-white text-base">Increment</text>
      </view>
    </view>
  );
}

mount(() => <Counter />);
`;

const TSCONFIG_JSON = `{
  "compilerOptions": {
    "target": "ESNext",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "jsx": "preserve",
    "jsxImportSource": "solid-js",
    "strict": false,
    "esModuleInterop": true,
    "allowSyntheticDefaultImports": true,
    "skipLibCheck": true,
    "types": ["carbon-mini-runtime/types"]
  },
  "include": ["counter.tsx", "src/**/*"]
}
`;

const GITIGNORE = `node_modules
dist
.carbon-cache
bun.lock
`;

// Preset templates
const PRESET_BLANK_TOML = `[app]
name = "@@NAME@@"
version = "0.1.0"
display_name = "@@DISPLAY@@"

[runtime]
backend = "mini"
bytecode = true
`;

const PRESET_TAILWIND_TOML = `[app]
name = "@@NAME@@"
version = "0.1.0"
display_name = "@@DISPLAY@@"

[runtime]
backend = "mini"
bytecode = true

[tailwind]
enabled = true
`;

const PRESET_TAILWIND_PACKAGE = `{
  "name": "@@NAME@@",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "dependencies": {
    "carbon-mini-runtime": "file:@@PACKAGES@@/mini-runtime",
    "solid-js": "^1.9.0"
  },
  "devDependencies": {
    "carbon-vite-plugin-tailwind": "file:@@PACKAGES@@/vite-plugin-tailwind",
    "carbon-vite-plugin-transforms": "file:@@PACKAGES@@/vite-plugin-carbon-transforms",
    "tailwindcss": "^3.4.0",
    "typescript": "^5.6.0"
  }
}
`;

const PRESET_THREE_TOML = `[app]
name = "@@NAME@@"
version = "0.1.0"
display_name = "@@DISPLAY@@"

[runtime]
backend = "mini"
bytecode = true

[runtime.plugins]
canvas = { capabilities = ["gpu"] }
`;

const PRESET_THREE_PACKAGE = `{
  "name": "@@NAME@@",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "dependencies": {
    "carbon-mini-runtime": "file:@@PACKAGES@@/mini-runtime",
    "carbon-three-renderer": "file:@@PACKAGES@@/carbon-three-renderer",
    "solid-js": "^1.9.0",
    "three": "^r148"
  },
  "devDependencies": {
    "carbon-vite-plugin-tailwind": "file:@@PACKAGES@@/vite-plugin-tailwind",
    "carbon-vite-plugin-transforms": "file:@@PACKAGES@@/vite-plugin-carbon-transforms",
    "typescript": "^5.6.0"
  }
}
`;

interface InitArgs {
  name?: string;
  here: boolean;
  run: boolean;
  install: boolean;
  backend: string;
  preset: Preset;
}

function parseArgs(rest: string[]): InitArgs {
  const out: InitArgs = { here: false, run: false, install: true, backend: "mini", preset: "blank" };
  for (let i = 0; i < rest.length; i++) {
    const a = rest[i];
    if (a === "--here") out.here = true;
    else if (a === "--run" || a === "--start") out.run = true;
    else if (a === "--no-install") out.install = false;
    else if (a === "--install") out.install = true;
    else if (a === "--backend" || a === "-b") out.backend = rest[++i] ?? "mini";
    else if (a.startsWith("--backend=")) out.backend = a.slice("--backend=".length);
    else if (a === "--preset" || a === "-p") out.preset = (rest[++i] ?? "blank") as Preset;
    else if (a.startsWith("--preset=")) out.preset = a.slice("--preset=".length) as Preset;
    else if (!a.startsWith("-") && !out.name) out.name = a;
  }
  return out;
}

function slugify(s: string): string {
  let out = "";
  let lastDash = true;
  for (const ch of s) {
    if (/[A-Za-z0-9]/.test(ch)) {
      out += ch.toLowerCase();
      lastDash = false;
    } else if (!lastDash) {
      out += "-";
      lastDash = true;
    }
  }
  while (out.endsWith("-")) out = out.slice(0, -1);
  return out || "carbon-app";
}

function humanize(slug: string): string {
  return slug
    .split("-")
    .filter(Boolean)
    .map((w) => w[0].toUpperCase() + w.slice(1))
    .join(" ");
}

function packagesRelative(target: string, root: string): string {
  // Both inputs assumed already absolute (resolve()'d).
  const targetParts = target.toLowerCase().split(/[\\/]+/).filter(Boolean);
  const rootParts = root.toLowerCase().split(/[\\/]+/).filter(Boolean);
  if (targetParts.length < rootParts.length) {
    throw new Error(`target ${target} is shallower than carbon root ${root}`);
  }
  let common = 0;
  while (common < rootParts.length && targetParts[common] === rootParts[common]) common++;
  if (common !== rootParts.length) {
    throw new Error(`target ${target} is not inside carbon root ${root}`);
  }
  const depth = targetParts.length - common;
  if (depth === 0) return "./packages";
  return Array(depth).fill("..").join("/") + "/packages";
}

function isEmptyDir(p: string): boolean {
  if (!existsSync(p)) return true;
  try {
    return readdirSync(p).length === 0;
  } catch {
    return false;
  }
}

function render(tmpl: string, name: string, display: string, packages: string): string {
  return tmpl
    .replace(/@@NAME@@/g, name)
    .replace(/@@DISPLAY@@/g, display)
    .replace(/@@PACKAGES@@/g, packages);
}

export async function initCommand(rest: string[]): Promise<number> {
  const args = parseArgs(rest);
  const cwd = process.cwd();

  const nameInput = args.name ?? (args.here ? cwd.split(/[\\/]/).filter(Boolean).pop() : undefined);
  if (!nameInput) {
    log.error("init requires a project name. Try: carbon init my-app");
    return 1;
  }
  const slug = slugify(nameInput);
  const display = humanize(slug);
  const target = args.here ? cwd : resolve(cwd, slug);

  if (!isEmptyDir(target)) {
    log.error(`${target} exists and is not empty (use --here only on empty dirs)`);
    return 1;
  }

  let packagesRel: string;
  try {
    packagesRel = packagesRelative(target, CARBON_ROOT);
  } catch (e: any) {
    log.error(
      `${e?.message ?? e}\nFor now, run \`carbon init\` inside the carbon-native workspace ` +
        `(somewhere under ${CARBON_ROOT}). npm-published packages aren't ready yet.`,
    );
    return 1;
  }

  const t0 = performance.now();
  mkdirSync(target, { recursive: true });

  // Select templates based on preset
  let carbonTomlTmpl: string;
  let packageJsonTmpl: string;
  switch (args.preset) {
    case "tailwind":
      carbonTomlTmpl = PRESET_TAILWIND_TOML;
      packageJsonTmpl = PRESET_TAILWIND_PACKAGE;
      break;
    case "three":
      carbonTomlTmpl = PRESET_THREE_TOML;
      packageJsonTmpl = PRESET_THREE_PACKAGE;
      break;
    default:
      carbonTomlTmpl = PRESET_BLANK_TOML;
      packageJsonTmpl = PACKAGE_JSON_TMPL;
  }

  const carbonToml = render(carbonTomlTmpl, slug, display, packagesRel).replace(
    'backend = "mini"',
    `backend = "${args.backend}"`,
  );
  writeFileSync(join(target, "carbon.toml"), carbonToml);
  writeFileSync(join(target, "package.json"), render(packageJsonTmpl, slug, display, packagesRel));
  writeFileSync(join(target, "App.tsx"), render(COUNTER_TSX, slug, display, packagesRel));
  writeFileSync(join(target, "tsconfig.json"), TSCONFIG_JSON);
  writeFileSync(join(target, ".gitignore"), GITIGNORE);

  const scaffoldMs = performance.now() - t0;
  log.step(`${c.cyan(slug)} scaffolded in ${c.dim(target)} (${scaffoldMs.toFixed(1)} ms)`);

  if (args.install) {
    log.step(c.dim("running bun install…"));
    const r = spawnSync("bun", ["install"], { cwd: target, stdio: "inherit", shell: true });
    if (r.status && r.status !== 0) {
      log.warn(`bun install exited ${r.status} — you may need to run it manually`);
    }
  }

  if (args.run) {
    log.step(c.dim("starting carbon dev…"));
    const cliSrc = join(CARBON_ROOT, "cli", "src", "index.ts");
    const r = spawnSync("bun", [cliSrc, "dev", target], { stdio: "inherit", shell: true });
    return r.status ?? 0;
  }

  log.info(`${c.dim("done.")} cd ${target} && carbon dev`);
  return 0;
}

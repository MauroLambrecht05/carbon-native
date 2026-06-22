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

type Preset = "blank" | "blank-plugins" | "tailwind" | "tailwind-plugins" | "three";

const PRESET_HELP = `
Available presets:
  blank             — minimum: carbon-mini-runtime + solid-js (no plugins)
  blank-plugins     — blank + carbon-vite-plugin-transforms (console-stripping, etc.)
  tailwind          — blank + tailwind plugin (use class="..." in JSX)
  tailwind-plugins  — tailwind + carbon-vite-plugin-transforms
  three             — tailwind + three.js + carbon-three-renderer
`;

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

// Truly blank: just the runtime + solid-js. No vite plugins, no Tailwind.
const PRESET_BLANK_PACKAGE = `{
  "name": "@@NAME@@",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "dependencies": {
    "carbon-mini-runtime": "file:@@PACKAGES@@/mini-runtime",
    "solid-js": "^1.9.0"
  },
  "devDependencies": {
    "typescript": "^5.6.0"
  }
}
`;

// Blank + carbon-vite-plugin-transforms (console.log stripping, debug
// strip, build-time codemod hooks).
const PRESET_BLANK_PLUGINS_PACKAGE = `{
  "name": "@@NAME@@",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "dependencies": {
    "carbon-mini-runtime": "file:@@PACKAGES@@/mini-runtime",
    "solid-js": "^1.9.0"
  },
  "devDependencies": {
    "carbon-vite-plugin-transforms": "file:@@PACKAGES@@/vite-plugin-carbon-transforms",
    "typescript": "^5.6.0"
  }
}
`;

// Tailwind + transforms (the original "default" — kept for the most
// useful all-rounder preset).
const PRESET_TAILWIND_PLUGINS_PACKAGE = `{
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

// Counter template using inline styles only — works in EVERY preset
// (blank, tailwind, three) because the runtime parses style props directly.
const COUNTER_TSX_PLAIN = `// App.tsx — your starting point. Edit and \`carbon dev\` will hot-reload
// while preserving Solid signal values.

import { mount, createPersistentSignal } from "carbon-mini-runtime";

function App() {
  // createPersistentSignal: value survives \`carbon dev\` HMR reloads.
  const [count, setCount] = createPersistentSignal("counter.count", 0);

  return (
    <view style={{
      background: "#0f172a",
      padding: 28,
      gap: 16,
      width: "100%",
      height: "100%",
    }}>
      <text style={{ color: "#f1f5f9", font_size: 28 }}>@@DISPLAY@@</text>
      <text style={{ color: "#94a3b8", font_size: 14 }}>
        Edit App.tsx and save to hot-reload.
      </text>

      <view style={{
        background: "#1e293b",
        border_radius: 12,
        padding: 24,
        gap: 12,
        align_items: "center",
        width: 240,
      }}>
        <text style={{ color: "#94a3b8", font_size: 12 }}>COUNT</text>
        <text style={{ color: "#f1f5f9", font_size: 48 }}>{count()}</text>
      </view>

      <view style={{ flex_direction: "row", gap: 10 }}>
        <view
          style={{
            background: "#ef4444",
            border_radius: 8,
            padding: 12,
            width: 110,
            height: 44,
            align_items: "center",
            justify_content: "center",
          }}
          onClick={() => setCount(c => c - 1)}
        >
          <text style={{ color: "#ffffff", font_size: 15 }}>Decrement</text>
        </view>
        <view
          style={{
            background: "#3b82f6",
            border_radius: 8,
            padding: 12,
            width: 110,
            height: 44,
            align_items: "center",
            justify_content: "center",
          }}
          onClick={() => setCount(c => c + 1)}
        >
          <text style={{ color: "#ffffff", font_size: 15 }}>Increment</text>
        </view>
      </view>
    </view>
  );
}

mount(() => <App />);
`;

// Tailwind variant — same structure but class strings the Tailwind plugin
// will compile. Used for tailwind / tailwind-plugins / three presets.
const COUNTER_TSX_TAILWIND = `// App.tsx — your starting point. Edit and \`carbon dev\` will hot-reload
// while preserving Solid signal values.

import { mount, createPersistentSignal } from "carbon-mini-runtime";

function App() {
  const [count, setCount] = createPersistentSignal("counter.count", 0);

  return (
    <view class="p-7 gap-4 flex flex-col bg-slate-900" style={{ width: "100%", height: "100%" }}>
      <text class="text-2xl text-slate-100">@@DISPLAY@@</text>
      <text class="text-sm text-slate-400">Edit App.tsx and save to hot-reload.</text>

      <view class="p-6 gap-3 flex flex-col bg-slate-800 rounded-xl items-center" style={{ width: 240 }}>
        <text class="text-xs text-slate-400">COUNT</text>
        <text class="text-5xl text-slate-100">{count()}</text>
      </view>

      <view class="gap-2 flex flex-row">
        <view
          class="p-3 bg-red-500 rounded-md flex items-center justify-center"
          style={{ width: 110, height: 44 }}
          onClick={() => setCount(c => c - 1)}
        >
          <text class="text-white text-base">Decrement</text>
        </view>
        <view
          class="p-3 bg-blue-500 rounded-md flex items-center justify-center"
          style={{ width: 110, height: 44 }}
          onClick={() => setCount(c => c + 1)}
        >
          <text class="text-white text-base">Increment</text>
        </view>
      </view>
    </view>
  );
}

mount(() => <App />);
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
  "include": ["App.tsx", "src/**/*"]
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

// Tailwind only — class="..." support but no transforms plugin.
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

const VALID_PRESETS: Preset[] = ["blank", "blank-plugins", "tailwind", "tailwind-plugins", "three"];

export async function initCommand(rest: string[]): Promise<number> {
  // Show preset help and exit early
  if (rest.includes("--list-presets") || rest.includes("--help") || rest.includes("-h")) {
    log.info(`Usage: carbon init <name> [--preset <preset>] [--here] [--no-install] [--run]`);
    log.info(PRESET_HELP);
    return 0;
  }

  const args = parseArgs(rest);
  const cwd = process.cwd();

  // Validate preset name — unknown values used to silently fall back to "blank".
  if (!VALID_PRESETS.includes(args.preset)) {
    log.error(`Unknown preset "${args.preset}". Run 'carbon init --list-presets' to see options.`);
    return 1;
  }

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
    case "blank-plugins":
      carbonTomlTmpl = PRESET_BLANK_TOML;
      packageJsonTmpl = PRESET_BLANK_PLUGINS_PACKAGE;
      break;
    case "tailwind":
      carbonTomlTmpl = PRESET_TAILWIND_TOML;
      packageJsonTmpl = PRESET_TAILWIND_PACKAGE;
      break;
    case "tailwind-plugins":
      carbonTomlTmpl = PRESET_TAILWIND_TOML;
      packageJsonTmpl = PRESET_TAILWIND_PLUGINS_PACKAGE;
      break;
    case "three":
      carbonTomlTmpl = PRESET_THREE_TOML;
      packageJsonTmpl = PRESET_THREE_PACKAGE;
      break;
    case "blank":
    default:
      carbonTomlTmpl = PRESET_BLANK_TOML;
      packageJsonTmpl = PRESET_BLANK_PACKAGE;
  }

  const carbonToml = render(carbonTomlTmpl, slug, display, packagesRel).replace(
    'backend = "mini"',
    `backend = "${args.backend}"`,
  );
  // Choose plain (inline styles) for blank/blank-plugins, Tailwind variant
  // for tailwind/tailwind-plugins/three presets.
  const usesTailwind = args.preset === "tailwind"
    || args.preset === "tailwind-plugins"
    || args.preset === "three";
  const counterTmpl = usesTailwind ? COUNTER_TSX_TAILWIND : COUNTER_TSX_PLAIN;

  writeFileSync(join(target, "carbon.toml"), carbonToml);
  writeFileSync(join(target, "package.json"), render(packageJsonTmpl, slug, display, packagesRel));
  writeFileSync(join(target, "App.tsx"), render(counterTmpl, slug, display, packagesRel));
  writeFileSync(join(target, "tsconfig.json"), TSCONFIG_JSON);
  writeFileSync(join(target, ".gitignore"), GITIGNORE);

  const scaffoldMs = performance.now() - t0;
  log.step(`${c.cyan(slug)} scaffolded with preset ${c.cyan(args.preset)} in ${c.dim(target)} (${scaffoldMs.toFixed(1)} ms)`);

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

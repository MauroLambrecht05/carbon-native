#!/usr/bin/env bun
// carbon — entrypoint. Routes subcommands.
//
// Command modules are dynamic-imported so that lightweight invocations
// (`--help`, `--version`, unknown command) don't pay the cost of evaluating
// vite/rollup/babel at module load time. This shaves real wall-clock off the
// compiled binary and cuts cold-start under bun-runtime as well.

import { log, c } from "./log.ts";

const HELP = `
${c.bold("carbon")} — desktop-app framework CLI

${c.bold("Usage:")}
  carbon <command> [options] [project-dir]

${c.bold("Commands:")}
  ${c.cyan("init")}      Scaffold a new project (alias: new)
  ${c.cyan("run")}       Build everything that needs building, then launch the app
  ${c.cyan("build")}     Build UI + shell + runtime, but don't launch
  ${c.cyan("dev")}       Watch source, auto-rebuild + auto-relaunch on change
  ${c.cyan("plugin")}    Manage native plugins (new / build / install / list / info)
  ${c.cyan("create")}    Deprecated alias of init
  ${c.cyan("signer")}    Ed25519 signing and key management
  ${c.cyan("bundle")}    Create OS-specific installers
  ${c.cyan("publish")}   Manage app releases and updates
  ${c.cyan("doctor")}    Check toolchain dependencies

${c.bold("Options:")}
  ${c.dim("-r, --runtime <name>")}    Override the carbon.toml [runtime] backend
                          (one of: webview2, mini, verso)
  ${c.dim("-h, --help")}              Show this help

${c.bold("Examples:")}
  ${c.dim("$")} cd examples/hello && carbon run
  ${c.dim("$")} carbon run --runtime mini
  ${c.dim("$")} carbon build ./path/to/app
  ${c.dim("$")} carbon signer generate --name myapp
  ${c.dim("$")} carbon bundle --target nsis
  ${c.dim("$")} carbon publish app --version 1.0.0
  ${c.dim("$")} carbon doctor
`;

function printHelp() {
  console.log(HELP);
}

async function main(argv: string[]): Promise<number> {
  const [, , cmd, ...rest] = argv;

  switch (cmd) {
    case "run": {
      const { runCommand } = await import("./commands/run.ts");
      return await runCommand(rest);
    }
    case "build": {
      const { buildCommand } = await import("./commands/build.ts");
      return await buildCommand(rest);
    }
    case "dev": {
      const { devCommand } = await import("./commands/dev.ts");
      return await devCommand(rest);
    }
    case "init":
    case "new": {
      const { initCommand } = await import("./commands/init.ts");
      return await initCommand(rest);
    }
    case "create": {
      const { createCommand } = await import("./commands/create.ts");
      return await createCommand(rest);
    }
    case "plugin": {
      const { pluginCommand } = await import("./commands/plugin.ts");
      return await pluginCommand(rest);
    }
    case "signer": {
      const { signerCommand } = await import("./commands/signer.ts");
      return await signerCommand(rest);
    }
    case "bundle": {
      const { bundleCommand } = await import("./commands/bundle.ts");
      return await bundleCommand(rest);
    }
    case "publish": {
      const { publishCommand } = await import("./commands/publish.ts");
      return await publishCommand(rest);
    }
    case "doctor": {
      const { doctorCommand } = await import("./commands/doctor.ts");
      return await doctorCommand(rest);
    }
    case undefined:
    case "help":
    case "--help":
    case "-h":
      printHelp();
      return 0;
    case "--version":
    case "-v":
      // Read from package.json at runtime to avoid drift.
      const pkg = await import("../package.json", { with: { type: "json" } });
      console.log(`carbon ${(pkg as any).default.version}`);
      return 0;
    default:
      log.error(`unknown command: ${c.red(cmd)}`);
      printHelp();
      return 1;
  }
}

// Wrapped so this entry compiles to a CJS-friendly form (needed for
// `bun build --compile --bytecode`, which doesn't allow top-level await).
main(process.argv)
  .then((exitCode) => process.exit(exitCode))
  .catch((e) => { log.error(e?.message ?? String(e)); process.exit(1); });

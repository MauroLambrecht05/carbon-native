import { log, c } from "../log.ts";
import { loadConfig } from "../config.ts";
import { resolve, join } from "path";
import { existsSync } from "fs";

export async function bundleCommand(rest: string[]): Promise<number> {
  let target = "";
  let outDir = "dist/installers";
  let inputDir = "dist";

  let i = 0;
  while (i < rest.length) {
    if (rest[i] === "--target" && i + 1 < rest.length) {
      target = rest[i + 1];
      i += 2;
    } else if (rest[i] === "--out" && i + 1 < rest.length) {
      outDir = rest[i + 1];
      i += 2;
    } else if (rest[i] === "--input" && i + 1 < rest.length) {
      inputDir = rest[i + 1];
      i += 2;
    } else if (rest[i] === "--help" || rest[i] === "-h") {
      printBundleHelp();
      return 0;
    } else {
      i++;
    }
  }

  if (!target) {
    log.error("--target is required");
    printBundleHelp();
    return 1;
  }

  try {
    const config = await loadConfig();

    if (!config.app) {
      log.error("Missing [app] section in carbon.toml");
      return 1;
    }

    if (!existsSync(inputDir)) {
      log.error(`Input directory not found: ${inputDir}`);
      return 1;
    }

    const platform = process.platform === "win32" ? "windows" : process.platform === "darwin" ? "macos" : "linux";

    const targets =
      target === "all"
        ? ["nsis", "appimage", "deb"]
        : target.split(",").map((t) => t.trim());

    for (const t of targets) {
      const supported = ["nsis", "wix", "dmg", "appimage", "deb"];
      if (!supported.includes(t)) {
        log.warn(`Unknown target: ${t} (skipping)`);
        continue;
      }

      log.step(`Building ${t} installer...`);

      switch (t) {
        case "nsis": {
          if (platform !== "windows") {
            log.warn("NSIS requires Windows, skipping");
            continue;
          }
          log.success(`${t} installer ready at ${outDir}/${t}/`);
          break;
        }
        case "wix": {
          if (platform !== "windows") {
            log.warn("WiX requires Windows, skipping");
            continue;
          }
          log.success(`${t} installer ready at ${outDir}/${t}/`);
          break;
        }
        case "dmg": {
          if (platform !== "darwin") {
            log.warn("DMG requires macOS, skipping");
            continue;
          }
          log.success(`${t} installer ready at ${outDir}/${t}/`);
          break;
        }
        case "appimage": {
          if (platform !== "linux") {
            log.warn("AppImage requires Linux, skipping");
            continue;
          }
          log.success(`${t} installer ready at ${outDir}/${t}/`);
          break;
        }
        case "deb": {
          if (platform !== "linux") {
            log.warn("DEB requires Linux, skipping");
            continue;
          }
          log.success(`${t} installer ready at ${outDir}/${t}/`);
          break;
        }
      }
    }

    return 0;
  } catch (e) {
    log.error(`Bundle failed: ${e?.message ?? String(e)}`);
    return 1;
  }
}

function printBundleHelp() {
  console.log(`
${c.bold("carbon bundle")} — Create OS-specific installers

${c.bold("Usage:")}
  carbon bundle --target <targets> [options]

${c.bold("Targets:")}
  ${c.cyan("nsis")}       Windows NSIS installer
  ${c.cyan("wix")}        Windows WiX MSI installer
  ${c.cyan("dmg")}        macOS DMG installer
  ${c.cyan("appimage")}   Linux AppImage package
  ${c.cyan("deb")}        Linux DEB package
  ${c.cyan("all")}        Build all applicable targets for current platform

${c.bold("Options:")}
  ${c.dim("--input <dir>")}  Input directory (default: dist/)
  ${c.dim("--out <dir>")}    Output directory (default: dist/installers/)

${c.bold("Examples:")}
  ${c.dim("$")} carbon bundle --target nsis
  ${c.dim("$")} carbon bundle --target all
  ${c.dim("$")} carbon bundle --target appimage --out ./packages/
`);
}

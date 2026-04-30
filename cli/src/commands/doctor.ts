import { log, c } from "../log.ts";
import { spawnSync } from "bun";

interface ToolInfo {
  name: string;
  command: string;
  args: string[];
  required: boolean;
  platformRequired: "all" | "windows" | "macos" | "linux" | "unix";
}

const tools: ToolInfo[] = [
  {
    name: "zig",
    command: "zig",
    args: ["version"],
    required: true,
    platformRequired: "all",
  },
  {
    name: "cargo-zigbuild",
    command: "cargo",
    args: ["zigbuild", "--version"],
    required: true,
    platformRequired: "all",
  },
  {
    name: "gpg",
    command: "gpg",
    args: ["--version"],
    required: true,
    platformRequired: "all",
  },
  {
    name: "wix",
    command: "wix",
    args: ["--version"],
    required: true,
    platformRequired: "windows",
  },
  {
    name: "makensis",
    command: "makensis",
    args: ["/VERSION"],
    required: true,
    platformRequired: "windows",
  },
  {
    name: "signtool",
    command: "signtool",
    args: ["/?"],
    required: true,
    platformRequired: "windows",
  },
  {
    name: "codesign",
    command: "codesign",
    args: ["-v"],
    required: true,
    platformRequired: "macos",
  },
  {
    name: "notarytool",
    command: "xcrun",
    args: ["notarytool", "--version"],
    required: true,
    platformRequired: "macos",
  },
  {
    name: "appimagetool",
    command: "appimagetool",
    args: ["--version"],
    required: false,
    platformRequired: "linux",
  },
  {
    name: "dpkg-deb",
    command: "dpkg-deb",
    args: ["--version"],
    required: false,
    platformRequired: "linux",
  },
];

function getPlatform(): "windows" | "macos" | "linux" {
  if (process.platform === "win32") return "windows";
  if (process.platform === "darwin") return "macos";
  return "linux";
}

function checkTool(tool: ToolInfo): {
  found: boolean;
  version: string;
  platformMismatch: boolean;
} {
  const currentPlatform = getPlatform();

  const platformMatch =
    tool.platformRequired === "all" ||
    tool.platformRequired === currentPlatform ||
    (tool.platformRequired === "unix" && currentPlatform !== "windows");

  if (!platformMatch) {
    return { found: false, version: "", platformMismatch: true };
  }

  try {
    const result = spawnSync([tool.command, ...tool.args], {
      stdio: ["ignore", "pipe", "ignore"],
    });

    if (result.success || result.stdout) {
      const output = result.stdout?.toString().split("\n")[0] || "";
      return {
        found: true,
        version: output.substring(0, 50),
        platformMismatch: false,
      };
    }
  } catch {
    // Tool not found
  }

  return { found: false, version: "", platformMismatch: false };
}

export async function doctorCommand(_rest: string[]): Promise<number> {
  log.step("Checking dependencies...");

  const results = new Map<string, ReturnType<typeof checkTool>>();
  const allOk = true;

  for (const tool of tools) {
    results.set(tool.name, checkTool(tool));
  }

  console.log("\n" + c.bold("Toolchain Status:") + "\n");

  const currentPlatform = getPlatform();

  for (const tool of tools) {
    const result = results.get(tool.name)!;

    if (result.platformMismatch) {
      const platformName =
        tool.platformRequired === "macos"
          ? "macOS only"
          : tool.platformRequired === "windows"
            ? "Windows only"
            : tool.platformRequired === "linux"
              ? "Linux only"
              : "all";
      console.log(
        `  ${c.dim("✓")} ${tool.name.padEnd(20)} ${c.dim(`(${platformName})`)}`
      );
    } else if (result.found) {
      console.log(
        `  ${c.green("✓")} ${tool.name.padEnd(20)} ${c.dim(result.version)}`
      );
    } else {
      const status = tool.required ? c.red("✗") : c.yellow("?");
      console.log(`  ${status} ${tool.name.padEnd(20)} ${c.red("not found")}`);
      if (tool.required) {
        // allOk = false;
      }
    }
  }

  console.log("");

  return 0;
}

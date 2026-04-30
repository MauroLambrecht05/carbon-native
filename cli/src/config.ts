// Loads + validates carbon.toml from the project dir.

import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { parse as parseToml } from "smol-toml";
import { isBackend, type BackendName } from "./paths.ts";

export interface CarbonConfig {
  app: {
    name: string;
    version: string;
    display_name?: string;
    dev_url?: string;
  };
  runtime: {
    backend: BackendName;
    /** Compile JS bundle to QuickJS bytecode + lz4 at build time. Off by default
     * because for small bundles the decompression overhead breaks even with
     * the parse savings. Worth turning on for ≥50 KB bundles. */
    bytecode: boolean;
  };
  // Updater configuration
  updater?: {
    enabled: boolean;
    pubkey: string;
    url: string;
    channel: string;
    crash_threshold: number;
  };
  // Other sections (window, capabilities, plugins) are passed through but
  // consumed by the runtime, not the CLI.
  raw: Record<string, unknown>;
}

export async function loadConfig(projectDir: string = "."): Promise<CarbonConfig> {
  return loadCarbonConfig(projectDir);
}

export function loadCarbonConfig(projectDir: string): CarbonConfig {
  const path = join(projectDir, "carbon.toml");
  if (!existsSync(path)) {
    throw new Error(`carbon.toml not found in ${projectDir}`);
  }
  const text = readFileSync(path, "utf8");
  let parsed: Record<string, any>;
  try {
    parsed = parseToml(text) as Record<string, any>;
  } catch (e: any) {
    throw new Error(`carbon.toml parse error: ${e.message}`);
  }

  const app = parsed.app;
  if (!app?.name || !app?.version) {
    throw new Error(`carbon.toml: [app] requires "name" and "version"`);
  }

  // Default backend is webview2 if unspecified — matches the Rust core's default.
  const backend = parsed.runtime?.backend ?? "webview2";
  if (!isBackend(backend)) {
    throw new Error(
      `carbon.toml [runtime].backend = "${backend}" is not one of: webview2, mini, verso`
    );
  }
  const bytecode = Boolean(parsed.runtime?.bytecode ?? false);

  const updater = parsed.updater ? {
    enabled: parsed.updater.enabled ?? true,
    pubkey: parsed.updater.pubkey ?? "",
    url: parsed.updater.url ?? "",
    channel: parsed.updater.channel ?? "stable",
    crash_threshold: parsed.updater.crash_threshold ?? 3,
  } : undefined;

  return {
    app: {
      name: app.name,
      version: app.version,
      display_name: app.display_name,
      dev_url: app.dev_url,
    },
    runtime: { backend, bytecode },
    updater,
    raw: parsed,
  };
}

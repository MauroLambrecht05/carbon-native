#!/usr/bin/env bun
// Quick test of installer generation logic
// Usage: bun test-installers.ts

import { generateNSIS } from "./cli/src/installers/nsis";
import { generateDEB } from "./cli/src/installers/deb";
import { generateAppImage } from "./cli/src/installers/appimage";
import { generateDMG } from "./cli/src/installers/dmg";
import { generateWiX } from "./cli/src/installers/wix";

async function test() {
  const testConfig = {
    app: {
      name: "testapp",
      display_name: "Test Application",
      version: "1.0.0",
      dev_url: undefined,
    },
    runtime: {
      backend: "mini",
      bytecode: false,
    },
    raw: {},
  };

  console.log("Testing NSIS generation...");
  const nsis = await generateNSIS(testConfig, "carbon-mini.exe", "dist/installers");
  console.log("✓ NSIS generated:", nsis.split("\n").length, "lines");

  console.log("\nTesting WiX generation...");
  const wix = await generateWiX(testConfig, "carbon-mini.exe", "dist/installers");
  console.log("✓ WiX generated:", wix.split("\n").length, "lines");

  console.log("\nTesting DMG generation...");
  const dmg = await generateDMG(testConfig, "TestApp.app", "dist/installers");
  console.log("✓ DMG config generated:", JSON.parse(dmg).title);

  console.log("\nTesting AppImage generation...");
  const appimage = await generateAppImage(testConfig, "carbon-mini", "dist/installers");
  console.log("✓ AppImage config generated");

  console.log("\nTesting DEB generation...");
  const deb = await generateDEB(testConfig, "carbon-mini", "dist/installers");
  const debConfig = JSON.parse(deb);
  console.log("✓ DEB package name:", debConfig.packageName);

  console.log("\n✅ All installer generators working!");
}

test().catch((e) => {
  console.error("❌ Test failed:", e.message);
  process.exit(1);
});

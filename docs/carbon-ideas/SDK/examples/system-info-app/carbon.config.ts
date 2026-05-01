import { defineConfig } from "@carbon/cli";

export default defineConfig({
  app: {
    name: "System Info",
    id: "com.example.system-info",
    version: "0.1.0",
  },
  window: {
    title: "System Info",
    width: 720,
    height: 480,
    resizable: true,
  },
  build: {
    entry: "./src/main.ts",
    target: "skia",
  },
  plugins: [
    {
      path: "./plugins/sysinfo",
      lang: "rust",
      // The grant must be a superset of plugin.toml::permissions.required
      // and may include any of the optionals. carbon plugin check fails
      // the build if a required capability is missing.
      permissions: {
        "os.info":  true,
        "fs.read":  ["/proc/**", "/sys/devices/system/cpu/**"],
        // Optional in the manifest; including it here lights up the
        // GeoIP enrichment in `commands/whoami.rs`.
        "net.http": ["https://api.ipify.org/", "https://ipapi.co/"],
        "rpc.call": [],
      },
    },
  ],
});

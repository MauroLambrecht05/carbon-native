# Project Layout and `tauri.conf.json`

> Sourced from training knowledge of Tauri 2.x; verify against current docs before implementation.

Canonical references:
- https://v2.tauri.app/start/project-structure/
- https://v2.tauri.app/reference/config/

## Project Layout

A Tauri 2.x application is a hybrid project: a frontend (any web stack) plus a Rust workspace under `src-tauri/`.

```
my-app/
├── package.json                  # Frontend manifest (npm/pnpm/yarn/bun)
├── index.html                    # Frontend entry (or framework-specific)
├── src/                          # Frontend source (JS/TS/Svelte/Vue/React/...)
├── dist/  | build/  | .output/   # Frontend build output (configurable)
└── src-tauri/
    ├── Cargo.toml                # Rust crate manifest for the Tauri app
    ├── Cargo.lock
    ├── build.rs                  # Calls tauri_build::build()
    ├── tauri.conf.json           # Main Tauri config (JSON / JSON5 / TOML supported)
    ├── tauri.<platform>.conf.json  # Per-platform overrides (e.g. tauri.linux.conf.json)
    ├── src/
    │   ├── main.rs               # Desktop entry (#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")])
    │   └── lib.rs                # Shared entry — required for mobile (run() function)
    ├── capabilities/
    │   ├── default.json          # Default capability set referenced from config
    │   └── *.json                # Additional capability files
    ├── icons/
    │   ├── icon.png              # 1024x1024 source icon
    │   ├── icon.ico              # Windows
    │   ├── icon.icns             # macOS
    │   ├── 32x32.png 128x128.png 128x128@2x.png ...
    │   └── Square*Logo.png       # MSIX / Windows Store assets
    ├── gen/
    │   ├── android/              # Generated Android Studio project
    │   ├── apple/                # Generated Xcode project
    │   └── schemas/              # Generated ACL schemas
    └── target/                   # Cargo build output (debug, release, bundle/)
```

### `Cargo.toml` (`src-tauri/Cargo.toml`)

Standard Rust manifest with Tauri-specific entries:

```toml
[package]
name = "my-app"
version = "0.1.0"
edition = "2021"

[lib]
name = "my_app_lib"
crate-type = ["staticlib", "cdylib", "rlib"]   # cdylib/staticlib needed for mobile

[build-dependencies]
tauri-build = { version = "2", features = [] }

[dependencies]
tauri = { version = "2", features = [] }
tauri-plugin-shell = "2"
serde = { version = "1", features = ["derive"] }
serde_json = "1"

[features]
custom-protocol = ["tauri/custom-protocol"]   # Used for production builds
```

## `tauri.conf.json` — Top-Level Keys

The schema is enforced by `tauri-build` and the CLI. All keys below are documented at https://v2.tauri.app/reference/config/.

```jsonc
{
  "$schema": "../node_modules/@tauri-apps/cli/schema.json",

  "productName": "Carbon",
  "version": "1.2.3",                    // or "../package.json" to read from frontend
  "identifier": "pro.delaware.carbon",   // reverse-DNS bundle id; required, immutable in stores

  "build": {
    "beforeDevCommand": "npm run dev",
    "beforeBuildCommand": "npm run build",
    "devUrl": "http://localhost:5173",
    "frontendDist": "../dist",
    "runner": null,                      // override cargo (e.g. "cross")
    "features": []                       // cargo features forwarded to the app crate
  },

  "app": {
    "windows": [
      {
        "label": "main",
        "title": "Carbon",
        "url": "/",
        "width": 1200, "height": 800,
        "minWidth": 800, "minHeight": 600,
        "resizable": true,
        "fullscreen": false,
        "decorations": true,
        "transparent": false,
        "alwaysOnTop": false,
        "center": true,
        "visible": true,
        "focus": true,
        "dragDropEnabled": true,
        "shadow": true,
        "theme": null,
        "titleBarStyle": "Visible",
        "hiddenTitle": false,
        "acceptFirstMouse": false,
        "tabbingIdentifier": null,
        "additionalBrowserArgs": null,
        "windowEffects": null
      }
    ],
    "security": {
      "csp": "default-src 'self'; img-src 'self' data: asset: https://asset.localhost",
      "devCsp": null,
      "freezePrototype": false,
      "dangerousDisableAssetCspModification": false,
      "assetProtocol": {
        "enable": true,
        "scope": ["$APPDATA/**", "$RESOURCE/**"]
      },
      "capabilities": ["default"],
      "pattern": { "use": "brownfield" }
    },
    "trayIcon": {
      "iconPath": "icons/tray.png",
      "iconAsTemplate": true,
      "menuOnLeftClick": true,
      "title": null,
      "tooltip": "Carbon"
    },
    "macOSPrivateApi": false,
    "withGlobalTauri": false,
    "enableGTKAppId": false
  },

  "bundle": {
    "active": true,
    "targets": "all",
    "createUpdaterArtifacts": true,
    "icon": [
      "icons/32x32.png",
      "icons/128x128.png",
      "icons/128x128@2x.png",
      "icons/icon.icns",
      "icons/icon.ico"
    ],
    "resources": ["resources/*"],
    "externalBin": ["bin/sidecar"],
    "copyright": "© 2026 Delaware",
    "category": "Productivity",
    "shortDescription": "Carbon desktop client",
    "longDescription": "...",
    "fileAssociations": [
      { "ext": ["carbon"], "name": "Carbon Document", "role": "Editor", "mimeType": "application/x-carbon" }
    ],
    "publisher": "Delaware",
    "homepage": "https://example.com",
    "license": "MIT",
    "licenseFile": "../LICENSE",

    "windows": {
      "certificateThumbprint": null,
      "digestAlgorithm": "sha256",
      "timestampUrl": "http://timestamp.digicert.com",
      "tsp": false,
      "webviewInstallMode": { "type": "downloadBootstrapper" },
      "allowDowngrades": true,
      "wix": {
        "language": ["en-US"],
        "template": null,
        "fragmentPaths": [],
        "componentGroupRefs": [],
        "componentRefs": [],
        "featureGroupRefs": [],
        "featureRefs": [],
        "mergeRefs": [],
        "bannerPath": null,
        "dialogImagePath": null,
        "license": null
      },
      "nsis": {
        "template": null,
        "license": null,
        "headerImage": null,
        "sidebarImage": null,
        "installerIcon": null,
        "installMode": "currentUser",
        "languages": ["English"],
        "displayLanguageSelector": false,
        "compression": "lzma",
        "preInstallSection": null,
        "postInstallSection": null,
        "preUninstallSection": null,
        "postUninstallSection": null
      },
      "signCommand": null
    },

    "macOS": {
      "frameworks": [],
      "minimumSystemVersion": "10.13",
      "exceptionDomain": null,
      "signingIdentity": "Developer ID Application: Acme (TEAMID)",
      "hardenedRuntime": true,
      "providerShortName": "TEAMID",
      "entitlements": "entitlements.plist",
      "dmg": {
        "background": null,
        "windowPosition": { "x": 400, "y": 200 },
        "windowSize": { "width": 660, "height": 400 },
        "appPosition": { "x": 180, "y": 170 },
        "applicationFolderPosition": { "x": 480, "y": 170 }
      }
    },

    "linux": {
      "deb": {
        "depends": ["libwebkit2gtk-4.1-0", "libgtk-3-0"],
        "recommends": [],
        "provides": [],
        "conflicts": [],
        "replaces": [],
        "files": {},
        "desktopTemplate": null,
        "section": "utils",
        "priority": "optional",
        "changelog": null,
        "preInstallScript": null,
        "postInstallScript": null,
        "preRemoveScript": null,
        "postRemoveScript": null
      },
      "rpm": {
        "license": "MIT",
        "depends": [],
        "release": "1",
        "epoch": 0,
        "files": {}
      },
      "appimage": {
        "bundleMediaFramework": false,
        "files": {}
      }
    },

    "iOS": {
      "developmentTeam": "TEAMID",
      "minimumSystemVersion": "13.0",
      "templateAppPath": null
    },
    "android": {
      "minSdkVersion": 24,
      "versionCode": null
    }
  },

  "plugins": {
    "updater": {
      "endpoints": ["https://example.com/updates/{{target}}/{{arch}}/{{current_version}}"],
      "pubkey": "dW50cnVzdGVkIGNvbW1lbnQ6...",
      "windows": { "installMode": "passive" }
    },
    "deep-link": {
      "schemes": ["carbon"],
      "domains": [{ "host": "example.com", "pathPrefix": ["/open"] }]
    }
  }
}
```

### Per-Platform Overrides

`tauri.linux.conf.json`, `tauri.macos.conf.json`, `tauri.windows.conf.json`, `tauri.android.conf.json`, `tauri.ios.conf.json` are merged on top of the base config when targeting that OS. Use `--config <path>` on the CLI to layer additional configs (env-style: dev vs staging vs prod).

### `capabilities/`

Each `*.json` (or `*.toml`) file under `src-tauri/capabilities/` is auto-discovered. The `app.security.capabilities` array in `tauri.conf.json` controls which are activated. See `05-capabilities-v2.md`.

### `icons/`

`tauri icon <source.png>` regenerates all required sizes/formats from a single 1024×1024 PNG.

# Build Pipeline

End-to-end picture for `carbon build`.

```
                ┌──────────────────────────────────────────────────────┐
project root    │ src/*.tsx   plugins/*/   assets/   carbon.config.ts │
                └──────────────────────────────────────────────────────┘
                                          │
                ┌─────────────────────────┴──────────────────────────────┐
                ▼                                                        ▼
   ┌──────────────────────┐                                ┌─────────────────────────┐
   │ plugin.toml → .d.ts  │                                │ config.ts → JSON        │
   │ (generator)          │                                │ (Node sidecar via swc)  │
   └──────────┬───────────┘                                └─────────────┬───────────┘
              │                                                          │
              ▼                                                          │
   ┌──────────────────────┐                                              │
   │ Babel pass            │ ◄── reads .carbon/types/*.d.ts              │
   │  - DSL plugin         │                                             │
   │  - babel-preset-char  │     emits .permissions.json per module      │
   │  - asset() resolver   │                                             │
   └──────────┬────────────┘                                             │
              ▼                                                          │
   ┌──────────────────────┐                                              │
   │ esbuild              │     bundle, minify, treeshake                │
   └──────────┬───────────┘                                              │
              ▼                                                          │
   ┌──────────────────────┐                                              │
   │ permission union     │ ──► carbon.permissions.lock                  │
   └──────────┬───────────┘                                              │
              ▼                                                          ▼
   ┌──────────────────────────────────────────────────────────────────────┐
   │ embedder crate (workspace member)                                    │
   │   include_dir!(".carbon/build/release/") → BUNDLE: &Dir              │
   │   plugins resolved from carbon-plugins.lock                          │
   │   permissions baked in                                               │
   └──────────────────────────┬───────────────────────────────────────────┘
                              ▼
                       cargo build --release --target <triple>
                              │
                              ▼
                         target/<triple>/release/<app-binary>
                              │
                              ▼
              ┌───────────────────────────────┐
              │ carbon-bundler                │
              │   msi  (wix)                  │
              │   nsis (makensis)             │
              │   dmg  (hdiutil + codesign)   │
              │   deb  (dpkg-deb)             │
              │   rpm  (rpmbuild)             │
              │   appimage (appimagetool)     │
              │   updater (tar.gz + .sig)     │
              └───────────────┬───────────────┘
                              ▼
                       dist/<triple>/<bundle>/...
```

## Stage details

### 1. Type generation (`plugin.toml → .d.ts`)

For each `plugins/<name>/plugin.toml`, walk `[commands]` and `[signals]`, emit:

```ts
// .carbon/types/<name>.d.ts
declare module 'carbon:native/<name>' {
  export function ping(args: { message: string }): Promise<string>;
  export const cpu: ReadonlySignal<number>;
}
```

This file is what backs the `native fn ping = my-plugin.ping` DSL form: the Babel plugin desugars to `import { ping } from 'carbon:native/my-plugin'` then a typed `invoke` wrapper. Pseudocode:

```rust
fn generate_dts(toml: &PluginToml) -> String {
    let mut out = String::new();
    writeln!(out, "declare module 'carbon:native/{}' {{", toml.name).unwrap();
    for cmd in &toml.commands {
        writeln!(out, "  export function {}(args: {}): Promise<{}>;",
                 cmd.name, ts_type_of(&cmd.args), ts_type_of(&cmd.returns)).unwrap();
    }
    for sig in &toml.signals {
        writeln!(out, "  export const {}: ReadonlySignal<{}>;",
                 sig.name, ts_type_of(&sig.payload)).unwrap();
    }
    writeln!(out, "}}").unwrap();
    out
}
```

### 2. Babel pass

Two orthogonal transforms in one pass:

1. The Carbon DSL plugin (`@carbon/babel-plugin-dsl`): one visitor per construct. Each visitor records metadata (permissions for `@needs`, asset paths for `asset()`) into a side-channel that is dumped to `<module>.permissions.json` and `<module>.assets.json`.
2. The framework preset (`babel-preset-char` or `babel-preset-solid-carbon`).

Run order matters: DSL first (because it produces `import` statements the preset must transform), preset second.

### 3. esbuild

Plain `--bundle --format=esm --platform=neutral --target=es2022 --minify`. External: `carbon:*` virtual modules (resolved by an esbuild plugin that delegates to the runtime).

### 4. Permission union

Walk every `.permissions.json`, union the strings:

```ts
{ "fs:read:assets", "fs:read:user-config", "shell:open" }
```

Diff against `carbon.permissions.lock`. If the lock is missing or stale and `--ci` is set, fail. Otherwise rewrite the lock and warn.

The lock is the source of truth for the runtime's enforcement layer; it's signed (alongside the bundle) at publish time, so a tampered build can't grant itself extra permissions.

### 5. Asset fingerprinting

Every `asset("logo.png")` call resolves to `assets/logo.<sha256-prefix>.png` in the bundled output. Pseudocode:

```rust
fn fingerprint(path: &Path, bytes: &[u8]) -> PathBuf {
    let hash = format!("{:x}", Sha256::digest(bytes));
    let stem = path.file_stem().unwrap().to_string_lossy();
    let ext = path.extension().unwrap().to_string_lossy();
    PathBuf::from(format!("assets/{stem}.{}.{ext}", &hash[..8]))
}
```

This makes `include_dir!`-baked assets immutable: a changed asset has a new path, the old one remains addressable for staged updates.

### 6. Sidecar resolution

`carbon.config.ts` may declare `sidecars: ["./bin/ffmpeg-${target}"]`. The build step:

1. Computes the target triple suffix.
2. Verifies each sidecar exists, runs `chmod +x` (Unix), strips signatures (macOS, will re-sign).
3. Adds them to the bundle under `bin/`.
4. Records absolute-path-at-runtime in `bundle.json` so the runtime can `Command::new(bundle_dir.join("bin/..."))`.

### 7. Embedder crate

A small Cargo workspace member generated at build time. It does three things:

```rust
use include_dir::{include_dir, Dir};

static BUNDLE: Dir<'_> = include_dir!("$OUT_DIR/bundle");
static PERMISSIONS: &[u8] = include_bytes!("$OUT_DIR/carbon.permissions.lock");
static PLUGINS_LOCK: &[u8] = include_bytes!("$OUT_DIR/carbon-plugins.lock");

fn main() -> ExitCode {
    carbon_runtime::launch(carbon_runtime::Config {
        bundle: &BUNDLE,
        permissions: PERMISSIONS,
        plugins_lock: PLUGINS_LOCK,
        product_name: env!("CARBON_PRODUCT_NAME"),
        // ...
    })
}
```

Plugins themselves: dynamic libs in `--standalone` builds are also `include_bytes!`'d and unpacked at first launch into `$LOCALAPPDATA/<app>/plugins/`. In default (engine-installed) builds they're resolved from the engine's plugin cache.

### 8. Bundler

`carbon-bundler` is an in-tree crate, not an external program. For each requested format it shells out to the relevant native tool with a hand-built argument list. WiX is the trickiest:

```rust
fn build_msi(bin: &Path, cfg: &BundleConfig, out: &Path) -> Result<()> {
    let wxs = render_wix_template(cfg)?; // handlebars
    let wxs_path = tmpdir.join("app.wxs");
    fs::write(&wxs_path, wxs)?;
    Command::new("wix").args(["build", wxs_path.as_str(), "-o", out.as_str()]).status()?.exit_ok()?;
    Ok(())
}
```

NSIS, dmg, deb, rpm, AppImage all follow the same shape; templates live under `carbon-bundler/templates/`.

The updater bundle is special: it's a `tar.gz` of just the binary + assets, plus a separate `.sig` file. The runtime updater consumes this format; installer formats are for first-install only.

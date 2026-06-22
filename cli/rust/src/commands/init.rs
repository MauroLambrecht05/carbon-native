//! `carbon init [name]` — scaffold a new project.
//!
//! Templates are `include_str!`-embedded at compile time so this command
//! does zero IO beyond the writes it absolutely needs. On a workspace-internal
//! init it's typically <5 ms wall-clock.
//!
//! Flags:
//!   --here          Scaffold in the current directory instead of <CWD>/<name>
//!   --run           After scaffolding, immediately exec `carbon dev` on it
//!   --no-install    Skip running `bun install` (default: install)
//!   --backend <b>   Override the [runtime] backend (default: mini)
//!   --preset <p>    Project stack preset (default: blank)
//!
//! Presets (dependency + config stacks):
//!   blank             Minimum: carbon-mini-runtime + solid-js (no plugins)
//!   blank-plugins     blank + carbon-vite-plugin-transforms (console-stripping etc.)
//!   tailwind          blank + Tailwind plugin (use class="..." in JSX)
//!   tailwind-plugins  tailwind + carbon-vite-plugin-transforms
//!   three             tailwind + three.js + carbon-three-renderer
//!
//! Examples:
//!   carbon init my-app                            # blank
//!   carbon init my-app --preset tailwind          # with Tailwind
//!   carbon init my-app --preset tailwind-plugins  # everything
//!   carbon init --list-presets                    # show preset table
//!
//! For now, init must be run inside the carbon-native workspace — the
//! generated `package.json` uses `file:` deps that point back into
//! `<CARBON_ROOT>/packages/`. Once these packages are published to npm we
//! can drop that constraint.
//!
//! Performance design:
//!   - All templates compiled into the binary (zero template-load IO).
//!   - One `mkdir_all` + sequential small writes (microseconds total).
//!   - `bun install` is the only slow part; can be skipped with --no-install.
//!   - --run chains to our own binary's `dev` command (no second cold-start
//!     of bun for a JS CLI).

use anyhow::{anyhow, bail, Result};
use dialoguer::{theme::ColorfulTheme, Input, Select};
use std::fs;
use std::path::Path;
use std::time::Instant;

use crate::log;
use crate::paths::carbon_root;
use crate::spawn;

// Templates embedded at compile time.
const CARBON_TOML: &str = include_str!("../templates/carbon.toml.tmpl");
const PACKAGE_JSON: &str = include_str!("../templates/package.json.tmpl");
/// Plain TSX entry template — explicit `mount(() => <App/>)`.
const COUNTER_TSX: &str = include_str!("../templates/counter.tsx");
/// .ctsx (carbon DSL) entry template — `@CarbonApp\nfunction App()`.
const COUNTER_CTSX: &str = include_str!("../templates/counter.ctsx");
const COUNTER_TSX_TAILWIND: &str = include_str!("../templates/counter-tailwind.tsx");
const STYLES_CSS: &str = include_str!("../templates/styles.css");
const TSCONFIG_JSON: &str = include_str!("../templates/tsconfig.json");
const VSCODE_SETTINGS: &str = include_str!("../templates/vscode-settings.json");
const VSCODE_EXTENSIONS: &str = include_str!("../templates/vscode-extensions.json");
const GITIGNORE: &str = include_str!("../templates/gitignore");

// Preset stacks
const PRESET_BLANK_TOML: &str = include_str!("../templates/preset-blank.toml.tmpl");
const PRESET_BLANK_PLUGINS_PACKAGE: &str =
    include_str!("../templates/preset-blank-plugins-package.json.tmpl");
const PRESET_TAILWIND_TOML: &str = include_str!("../templates/preset-tailwind.toml.tmpl");
const PRESET_TAILWIND_PACKAGE: &str =
    include_str!("../templates/preset-tailwind-package.json.tmpl");
const PRESET_TAILWIND_PLUGINS_PACKAGE: &str =
    include_str!("../templates/preset-tailwind-plugins-package.json.tmpl");
const PRESET_THREE_TOML: &str = include_str!("../templates/preset-three.toml.tmpl");
const PRESET_THREE_PACKAGE: &str = include_str!("../templates/preset-three-package.json.tmpl");
// React preset — react-reconciler-based adapter (react-mini-runtime) plus
// the optional Tier-1+2 DOM shim (carbon-dom-shim) for npm-package compat.
const PRESET_REACT_TOML: &str = include_str!("../templates/preset-react.toml.tmpl");
const PRESET_REACT_PACKAGE: &str = include_str!("../templates/preset-react-package.json.tmpl");
const COUNTER_REACT_TSX: &str = include_str!("../templates/counter-react.tsx");
/// React entry — imports App.tsx + carbon-dom-shim, calls render().
/// Mirrors the standard Vite/CRA layout where main.tsx is the entry and
/// App.tsx is the component tree.
const MAIN_REACT_TSX: &str = include_str!("../templates/main-react.tsx");
const TSCONFIG_REACT_JSON: &str = include_str!("../templates/tsconfig-react.json");

const PRESET_HELP: &str = "
Available presets:
  blank             Plain TSX entry, explicit mount() — no setup, works anywhere
  blank-plugins     blank + carbon-vite-plugin-transforms
  native            Carbon DSL: .csx entry file with @CarbonApp directive
  tailwind          blank + Tailwind plugin (use class=\"...\" in JSX)
  tailwind-plugins  tailwind + carbon-vite-plugin-transforms
  three             tailwind + three.js + carbon-three-renderer
  react             React 18 via react-mini-runtime + carbon-dom-shim
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Preset {
    /// Plain TSX entry file, explicit `mount(() => <App/>)`. The
    /// most-compatible preset — every editor accepts the source,
    /// every TS toolchain understands it, no extras to install.
    Blank,
    /// Blank + carbon-vite-plugin-transforms (console-strip, etc).
    BlankPlugins,
    /// Carbon-mini's custom DSL: `.csx` extension, `@CarbonApp`
    /// directive on a function. The build pipeline rewrites it; the
    /// optional carbon-csx-vscode extension provides syntax highlighting.
    Native,
    Tailwind,
    TailwindPlugins,
    Three,
    /// React 18+ via react-mini-runtime (react-reconciler adapter) +
    /// carbon-dom-shim for npm-package compatibility. JSX compiles with
    /// `@babel/preset-react` automatic-runtime + importSource set to
    /// react-mini-runtime/jsx-runtime.
    React,
}

impl Preset {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "blank" => Some(Preset::Blank),
            "blank-plugins" | "blank+plugins" => Some(Preset::BlankPlugins),
            "native" | "csx" | "carbon" => Some(Preset::Native),
            "tailwind" | "tw" => Some(Preset::Tailwind),
            "tailwind-plugins" | "tailwind+plugins" | "tw-plugins" => {
                Some(Preset::TailwindPlugins)
            }
            "three" | "3d" => Some(Preset::Three),
            "react" | "reactjs" | "react18" => Some(Preset::React),
            _ => None,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Preset::Blank => "blank",
            Preset::BlankPlugins => "blank-plugins",
            Preset::Native => "native",
            Preset::Tailwind => "tailwind",
            Preset::TailwindPlugins => "tailwind-plugins",
            Preset::Three => "three",
            Preset::React => "react",
        }
    }

    /// True if the preset uses React's JSX runtime + the react-mini-runtime
    /// adapter. Triggers a different tsconfig (`jsx: react-jsx` +
    /// `jsxImportSource: react-mini-runtime`) and a different entry
    /// template (counter-react.tsx with `render(<App/>)`).
    fn uses_react(&self) -> bool {
        matches!(self, Preset::React)
    }

    /// True if the preset uses Tailwind class strings in the demo template.
    fn uses_tailwind(&self) -> bool {
        matches!(
            self,
            Preset::Tailwind | Preset::TailwindPlugins | Preset::Three
        )
    }

    /// True if the preset writes a `.ctsx` entry file (carbon DSL).
    fn uses_ctsx(&self) -> bool {
        matches!(self, Preset::Native)
    }
}

#[derive(Debug)]
struct InitArgs {
    name: Option<String>,
    here: bool,
    run: bool,
    install: bool,
    backend: String,
    preset: Preset,
    /// True if the user passed `--preset` explicitly. When false, `run`
    /// shows an interactive picker if a TTY is attached.
    preset_explicit: bool,
    /// Set when --preset got an unknown value. We keep parsing so other
    /// flags still surface, but `run` will reject the command up front.
    bad_preset: Option<String>,
    /// True if the user passed `--yes`/`-y` to skip the interactive picker
    /// and use the default (blank). Useful for scripts.
    yes: bool,
}

fn parse_args(rest: &[String]) -> InitArgs {
    let mut out = InitArgs {
        name: None,
        here: false,
        run: false,
        install: true,
        backend: "mini".to_string(),
        preset: Preset::Blank,
        preset_explicit: false,
        bad_preset: None,
        yes: false,
    };
    let mut i = 0;
    while i < rest.len() {
        let a = &rest[i];
        match a.as_str() {
            "--here" => out.here = true,
            "--run" | "--start" => out.run = true,
            "--no-install" => out.install = false,
            "--install" => out.install = true,
            "--yes" | "-y" => out.yes = true,
            "--backend" | "-b" => {
                i += 1;
                if i < rest.len() {
                    out.backend = rest[i].clone();
                }
            }
            "--preset" | "-p" => {
                i += 1;
                if i < rest.len() {
                    match Preset::parse(&rest[i]) {
                        Some(p) => {
                            out.preset = p;
                            out.preset_explicit = true;
                        }
                        None => out.bad_preset = Some(rest[i].clone()),
                    }
                }
            }
            s if s.starts_with("--backend=") => {
                out.backend = s["--backend=".len()..].to_string();
            }
            s if s.starts_with("--preset=") => {
                let v = &s["--preset=".len()..];
                match Preset::parse(v) {
                    Some(p) => {
                        out.preset = p;
                        out.preset_explicit = true;
                    }
                    None => out.bad_preset = Some(v.to_string()),
                }
            }
            s if !s.starts_with('-') && out.name.is_none() => {
                out.name = Some(s.to_string());
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// Clean stale `packages/*/node_modules/` directories so the next
/// `bun install` recreates symlinks from a known-empty state.
///
/// Bun's workspace install is sensitive on Windows: when a new workspace
/// member is added, bun re-walks every package and tries to (re-)create
/// `node_modules/<dep>` symlinks. If a symlink target already exists it
/// errors with EEXIST. Wiping the per-package `node_modules/` dirs is a
/// targeted fix — workspace root `node_modules/` and `bun.lock` stay
/// untouched, so the recovery is fast (a few rmdir calls + bun's normal
/// resolution path on retry).
fn clean_workspace_package_node_modules(root: &Path) -> Result<()> {
    let packages_dir = root.join("packages");
    if !packages_dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(&packages_dir)? {
        let entry = entry?;
        let nm = entry.path().join("node_modules");
        if nm.exists() {
            // Best-effort — Windows can leave dangling junctions/symlinks
            // that fail the simple recursive remove. We log and continue
            // so a single stuck dir doesn't block the rest.
            if let Err(e) = fs::remove_dir_all(&nm) {
                log::warn(format!(
                    "couldn't remove {}: {} (skipping)",
                    nm.display(),
                    e
                ));
            }
        }
    }
    Ok(())
}

/// True when stdin is attached to a terminal (vs. piped/redirected).
/// Without this, scripts that pipe input to `carbon init` would hang or
/// consume their first line as the preset answer.
#[cfg(windows)]
fn is_stdin_tty() -> bool {
    // Windows: GetFileType on the stdin handle returns FILE_TYPE_CHAR for
    // a console; pipes/disks return FILE_TYPE_PIPE/FILE_TYPE_DISK.
    extern "system" {
        fn GetStdHandle(nstdhandle: u32) -> *mut std::ffi::c_void;
        fn GetFileType(hfile: *mut std::ffi::c_void) -> u32;
    }
    const STD_INPUT_HANDLE: u32 = 0xFFFF_FFF6; // -10 as u32
    const FILE_TYPE_CHAR: u32 = 0x0002;
    unsafe {
        let h = GetStdHandle(STD_INPUT_HANDLE);
        if h.is_null() || h as isize == -1 {
            return false;
        }
        GetFileType(h) == FILE_TYPE_CHAR
    }
}

#[cfg(not(windows))]
fn is_stdin_tty() -> bool {
    extern "C" {
        fn isatty(fd: i32) -> i32;
    }
    unsafe { isatty(0) != 0 }
}

/// Arrow-key preset picker (↑/↓ + Enter, Esc to abort). Returns None
/// when the user dismisses the prompt — caller should treat that as a
/// graceful exit.
fn pick_preset_interactive() -> Option<Preset> {
    let presets: &[(Preset, &str, &str)] = &[
        (Preset::Blank,           "blank",            "Plain TSX + explicit mount() — works in any editor, no setup"),
        (Preset::BlankPlugins,    "blank-plugins",    "blank + carbon-vite-plugin-transforms"),
        (Preset::Native,          "native",           "Carbon DSL: .csx entry + @CarbonApp directive"),
        (Preset::Tailwind,        "tailwind",         "blank + Tailwind plugin (class=\"...\" in JSX)"),
        (Preset::TailwindPlugins, "tailwind-plugins", "tailwind + carbon-vite-plugin-transforms"),
        (Preset::Three,           "three",            "tailwind + three.js + carbon-three-renderer"),
        (Preset::React,           "react",            "React 18 via react-mini-runtime + carbon-dom-shim"),
    ];

    let labels: Vec<String> = presets
        .iter()
        .map(|(_, name, desc)| format!("{:<18} {}", name, desc))
        .collect();

    let theme = ColorfulTheme::default();
    let result = Select::with_theme(&theme)
        .with_prompt("Which preset?")
        .items(&labels)
        .default(0)
        .interact_opt(); // _opt returns None on Esc

    match result {
        Ok(Some(idx)) => Some(presets[idx].0),
        _ => None,
    }
}

/// Arrow-key style line input for the project name. Returns the entered
/// string (slugified later by the caller) or None on abort.
fn pick_project_name_interactive() -> Option<String> {
    let theme = ColorfulTheme::default();
    let result = Input::<String>::with_theme(&theme)
        .with_prompt("Project name")
        .default("my-app".to_string())
        .validate_with(|input: &String| -> Result<(), &str> {
            let s = input.trim();
            if s.is_empty() {
                Err("name cannot be empty")
            } else if slugify(s).is_empty() {
                Err("name must contain at least one alphanumeric character")
            } else {
                Ok(())
            }
        })
        .interact_text();

    match result {
        Ok(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Err(_) => None,
    }
}

/// Sanitize a string for use as a project directory + package name.
fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "carbon-app".to_string()
    } else {
        out
    }
}

/// Make a human-friendly display name from a slug: "my-cool-app" -> "My Cool App".
fn humanize(slug: &str) -> String {
    slug.split('-')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(c) => c.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Compute the relative path from `target_dir` up to `root/packages` using
/// forward slashes (works in package.json on all platforms).
///
/// Both paths are taken as-is (no canonicalize) — `target_dir` may not exist
/// yet at call time.
fn packages_relative_to(target_dir: &Path, root: &Path) -> Result<String> {
    let target_components: Vec<_> = target_dir.components().collect();
    let root_components: Vec<_> = root.components().collect();
    if target_components.len() < root_components.len() {
        bail!(
            "target {} is shallower than carbon root {}",
            target_dir.display(),
            root.display()
        );
    }
    let mut common = 0;
    for (a, b) in target_components.iter().zip(root_components.iter()) {
        if a == b {
            common += 1;
        } else {
            break;
        }
    }
    if common != root_components.len() {
        bail!(
            "target {} is not inside carbon root {}",
            target_dir.display(),
            root.display()
        );
    }
    let depth = target_components.len() - common;
    let mut s = String::new();
    if depth == 0 {
        s.push('.');
    } else {
        for i in 0..depth {
            if i > 0 {
                s.push('/');
            }
            s.push_str("..");
        }
    }
    s.push_str("/packages");
    Ok(s)
}

fn render(template: &str, name: &str, display: &str, packages: &str) -> String {
    template
        .replace("@@NAME@@", name)
        .replace("@@DISPLAY@@", display)
        .replace("@@PACKAGES@@", packages)
}

fn write_file(target: &Path, name: &str, content: &str) -> Result<()> {
    let path = target.join(name);
    fs::write(&path, content).map_err(|e| anyhow!("write {}: {}", path.display(), e))?;
    Ok(())
}

fn is_empty_dir(p: &Path) -> Result<bool> {
    if !p.exists() {
        return Ok(true);
    }
    if !p.is_dir() {
        return Ok(false);
    }
    let mut entries = fs::read_dir(p)?;
    Ok(entries.next().is_none())
}

pub fn run(rest: &[String]) -> Result<i32> {
    // Show preset help and exit early.
    if rest.iter().any(|s| s == "--list-presets" || s == "--help" || s == "-h") {
        log::info("Usage: carbon init <name> [--preset <preset>] [--here] [--no-install] [--run]");
        log::info(PRESET_HELP);
        return Ok(0);
    }

    let mut args = parse_args(rest);

    // Reject unknown preset names loud (used to silently fall back to blank).
    if let Some(bad) = &args.bad_preset {
        log::error(format!(
            "Unknown preset \"{}\". Run 'carbon init --list-presets' to see options.",
            bad
        ));
        return Ok(1);
    }

    // Interactive prompts run only when stdin is a TTY (skip in CI / pipes
    // so scripts that pre-supply args still work).
    let interactive = is_stdin_tty() && !args.yes;

    // 1. Project name — prompt FIRST (before preset) when no positional
    //    name was passed and we're not in --here mode (where the cwd
    //    folder name supplies it).
    if interactive && args.name.is_none() && !args.here {
        match pick_project_name_interactive() {
            Some(n) => args.name = Some(n),
            None => {
                log::info("aborted.");
                return Ok(1);
            }
        }
    }

    // 2. Preset — prompt unless user passed --preset explicitly.
    if interactive && !args.preset_explicit {
        match pick_preset_interactive() {
            Some(p) => args.preset = p,
            None => {
                log::info("aborted.");
                return Ok(1);
            }
        }
    }

    let cwd = std::env::current_dir().map_err(|e| anyhow!("cwd: {}", e))?;

    // Derive the slug + target directory.
    let name_input = args.name.clone().or_else(|| {
        if args.here {
            cwd.file_name().map(|s| s.to_string_lossy().to_string())
        } else {
            None
        }
    });
    let slug = match name_input.as_deref() {
        Some(s) => slugify(s),
        None => {
            log::error("init requires a project name. Try: carbon init my-app");
            return Ok(1);
        }
    };
    let display = humanize(&slug);

    let target = if args.here { cwd.clone() } else { cwd.join(&slug) };

    if !is_empty_dir(&target)? {
        log::error(format!(
            "{} exists and is not empty (use --here only on empty dirs)",
            target.display()
        ));
        return Ok(1);
    }

    let root = carbon_root();
    let packages_rel = packages_relative_to(&target, &root).map_err(|e| {
        anyhow!(
            "{}\nFor now, run `carbon init` inside the carbon-native workspace \
             (somewhere under {}). npm-published packages aren't ready yet.",
            e,
            root.display()
        )
    })?;

    let t0 = Instant::now();
    fs::create_dir_all(&target).map_err(|e| anyhow!("mkdir {}: {}", target.display(), e))?;

    // Select templates based on preset.
    let (carbon_toml_tmpl, package_json_tmpl) = match args.preset {
        Preset::Blank => (PRESET_BLANK_TOML, PACKAGE_JSON),
        Preset::BlankPlugins => (PRESET_BLANK_TOML, PRESET_BLANK_PLUGINS_PACKAGE),
        Preset::Native => (PRESET_BLANK_TOML, PACKAGE_JSON),
        Preset::Tailwind => (PRESET_TAILWIND_TOML, PRESET_TAILWIND_PACKAGE),
        Preset::TailwindPlugins => (PRESET_TAILWIND_TOML, PRESET_TAILWIND_PLUGINS_PACKAGE),
        Preset::Three => (PRESET_THREE_TOML, PRESET_THREE_PACKAGE),
        Preset::React => (PRESET_REACT_TOML, PRESET_REACT_PACKAGE),
    };

    // Pick the entry-file template + filename:
    //   - native:  App.ctsx with @CarbonApp directive (carbon DSL)
    //   - tailwind/three: App.tsx with class="..." Tailwind utilities
    //   - react: App.tsx with React useState + render(<App/>)
    //   - blank/blank-plugins: App.tsx with explicit mount() (plain TSX)
    let (counter_tmpl, entry_filename) = if args.preset.uses_ctsx() {
        (COUNTER_CTSX, "App.ctsx")
    } else if args.preset.uses_react() {
        (COUNTER_REACT_TSX, "App.tsx")
    } else if args.preset.uses_tailwind() {
        (COUNTER_TSX_TAILWIND, "App.tsx")
    } else {
        (COUNTER_TSX, "App.tsx")
    };

    // Materialize templates with the right backend tucked in.
    let carbon_toml = render(carbon_toml_tmpl, &slug, &display, &packages_rel)
        .replace("backend = \"mini\"", &format!("backend = \"{}\"", args.backend));
    let package_json = render(package_json_tmpl, &slug, &display, &packages_rel);
    let counter_tsx = render(counter_tmpl, &slug, &display, &packages_rel);
    // React projects need a different tsconfig (jsx: react-jsx +
    // jsxImportSource pointed at react-mini-runtime). Other presets use
    // the default tsconfig with jsx: preserve.
    let tsconfig = if args.preset.uses_react() {
        TSCONFIG_REACT_JSON.to_string()
    } else {
        TSCONFIG_JSON.to_string()
    };
    let gitignore = GITIGNORE.to_string();

    write_file(&target, "carbon.toml", &carbon_toml)?;
    write_file(&target, "package.json", &package_json)?;
    write_file(&target, entry_filename, &counter_tsx)?;
    // React preset uses the standard Vite/CRA two-file layout: App.tsx
    // owns the component tree, main.tsx is the entry that calls render().
    // The build pipeline picks up main.tsx as the entry (entry-candidate
    // order in cli/src/steps.ts puts main.tsx ahead of App.tsx).
    if args.preset.uses_react() {
        let main_tsx = render(MAIN_REACT_TSX, &slug, &display, &packages_rel);
        write_file(&target, "main.tsx", &main_tsx)?;
    }
    write_file(&target, ".gitignore", &gitignore)?;
    // tsconfig.json — only emit for TSX presets. The native preset's
    // entry is .ctsx (not a TS file), and a tsconfig with the standard
    // `include: ["**/*.ts", "**/*.tsx"]` would error TS18003 "No
    // inputs were found in config file" because nothing matches.
    // Native projects don't need a tsconfig until the user adds .tsx
    // components themselves.
    if !args.preset.uses_ctsx() {
        write_file(&target, "tsconfig.json", &tsconfig)?;
    }

    // .vscode/ — only the `native` preset uses .csx + the
    // carbon-csx-vscode extension. Other presets are plain TSX with
    // built-in TS support, no editor configuration needed.
    if args.preset.uses_ctsx() {
        let vscode_dir = target.join(".vscode");
        fs::create_dir_all(&vscode_dir)
            .map_err(|e| anyhow!("mkdir {}: {}", vscode_dir.display(), e))?;
        fs::write(vscode_dir.join("settings.json"), VSCODE_SETTINGS)
            .map_err(|e| anyhow!("write .vscode/settings.json: {}", e))?;
        fs::write(vscode_dir.join("extensions.json"), VSCODE_EXTENSIONS)
            .map_err(|e| anyhow!("write .vscode/extensions.json: {}", e))?;
    }

    // Blank-family presets get a starter `styles.css`. Tailwind/three
    // presets use Tailwind utility classes directly so they don't need it.
    if !args.preset.uses_tailwind() {
        write_file(&target, "styles.css", STYLES_CSS)?;
    }

    let scaffold_ms = t0.elapsed().as_secs_f64() * 1000.0;
    log::step(format!(
        "{} scaffolded with preset {} in {} ({:.1} ms)",
        log::cyan(&slug),
        log::cyan(args.preset.name()),
        log::dim(&target.to_string_lossy()),
        scaffold_ms,
    ));

    if args.install {
        log::step(log::dim("running bun install…"));
        let code = spawn::run("bun", ["install"], Some(&target))?;
        if code != 0 {
            // Common Bun-on-Windows issue: stale per-package `node_modules/`
            // symlinks from a prior install conflict when a new workspace
            // member appears. Bun reports EEXIST and exits 1, but the user's
            // own deps are usually installed fine. Auto-recover by clearing
            // each `packages/*/node_modules/` and retrying once.
            log::warn(format!(
                "bun install exited {} — attempting one-shot recovery…",
                code
            ));
            if let Err(e) = clean_workspace_package_node_modules(&root) {
                log::warn(format!("couldn't clean stale workspace node_modules: {}", e));
            }
            let retry_code = spawn::run("bun", ["install"], Some(&target))?;
            if retry_code != 0 {
                log::warn(format!(
                    "bun install retry also exited {} — you may need to run it manually",
                    retry_code
                ));
            }
        }
    }

    // Print a setup summary so the user knows what was just configured.
    // Only the `native` preset has a custom DSL + recommended extension —
    // for the other presets the project is plain TSX and there's nothing
    // editor-specific to explain.
    if args.install && args.preset.uses_ctsx() {
        print_lsp_setup_summary(&target);
    }

    if args.run {
        log::step(log::dim("starting carbon dev…"));
        // Re-exec our own binary so we don't pay any JS-engine startup.
        let exe = std::env::current_exe()
            .map_err(|e| anyhow!("current_exe: {}", e))?;
        let target_str = target.to_string_lossy().to_string();
        return spawn::run(
            &exe.to_string_lossy(),
            ["dev", target_str.as_str()],
            None,
        );
    }

    log::info(format!(
        "{} cd {} && carbon dev",
        log::dim("done."),
        target.display()
    ));
    Ok(0)
}

/// Best-effort VS Code extension auto-install + setup summary.
///
/// We try `code --install-extension <path>` so the syntax highlighting
/// is live the next time the user opens the project. If `code` isn't
/// Recursively copy `from` into `to` (creating `to` if missing). Used
/// to drop the carbon-ctsx-vscode extension into VS Code's extensions
/// folder. We re-implement it here rather than pulling in a deps —
/// the tree is shallow (a few KB across ~10 files).
fn copy_dir_recursive(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to).map_err(|e| anyhow!("mkdir {}: {}", to.display(), e))?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        let ty = entry.file_type()?;
        if ty.is_dir() {
            copy_dir_recursive(&src, &dst)?;
        } else if ty.is_file() {
            fs::copy(&src, &dst).map_err(|e| {
                anyhow!("copy {} -> {}: {}", src.display(), dst.display(), e)
            })?;
        }
        // symlinks are skipped — none in our extension tree
    }
    Ok(())
}

/// VS Code (and Cursor / VSCodium / Code Insiders) load extensions
/// from `<home>/.vscode<flavor>/extensions/<publisher>.<name>-<version>/`.
/// We copy the carbon-ctsx-vscode folder into the standard VS Code
/// path so the user gets syntax highlighting + the .ctsx logo without
/// running any commands. Best-effort: failures don't block init.
///
/// Returns the install path on success, or None if we couldn't find
/// the extensions dir or the copy failed.
fn install_ctsx_extension() -> Option<std::path::PathBuf> {
    let root = carbon_root();
    let ext_src = root.join("packages/carbon-ctsx-vscode");
    if !ext_src.is_dir() {
        return None;
    }

    // Resolve the user's home directory. On Windows std::env::home_dir
    // is deprecated; USERPROFILE is the standard env var.
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()?;
    let extensions_dir = std::path::PathBuf::from(home).join(".vscode/extensions");
    if !extensions_dir.exists() {
        // VS Code isn't installed (or has never been opened). Skip.
        return None;
    }

    let target_dir = extensions_dir.join("carbon-mini.carbon-ctsx-vscode-0.1.0");
    if target_dir.exists() {
        // Already installed — leave it alone.
        return Some(target_dir);
    }

    if copy_dir_recursive(&ext_src, &target_dir).is_err() {
        return None;
    }
    Some(target_dir)
}

/// Print a short summary of what's wired up for the `native` preset
/// AND auto-install the carbon-ctsx-vscode extension. Auto-install
/// copies the extension directory into VS Code's per-user extensions
/// folder; if that fails (no VS Code installed, permissions, etc.)
/// we surface a one-line note instead of failing the init.
fn print_lsp_setup_summary(_target: &Path) {
    log::info("");
    log::info(format!("{}", log::cyan("Editor setup")));
    log::info(format!(
        "  {} App.ctsx is the entry — `@CarbonApp` directive on a function",
        log::dim("✓"),
    ));
    log::info(format!(
        "  {} .vscode/settings.json maps *.ctsx to the carbon-ctsx language",
        log::dim("✓"),
    ));

    match install_ctsx_extension() {
        Some(path) => {
            log::info(format!(
                "  {} carbon-ctsx-vscode extension installed at {}",
                log::dim("✓"),
                log::dim(&path.display().to_string()),
            ));
            log::info("");
            log::info(format!(
                "  Reload VS Code ({}) to pick up the new extension.",
                log::cyan("Developer: Reload Window"),
            ));
        }
        None => {
            log::info(format!(
                "  {} carbon-ctsx-vscode extension (not installed automatically)",
                log::dim("·"),
            ));
            let root = carbon_root();
            let ext_src = root.join("packages/carbon-ctsx-vscode");
            log::info("");
            log::info(format!(
                "  Source at {}",
                log::dim(&ext_src.display().to_string()),
            ));
            log::info(
                "  Copy that folder into your VS Code extensions dir to enable highlighting.",
            );
        }
    }
    log::info("");
}

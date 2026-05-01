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
//!   blank           Minimal stack — just the runtime, no demo code
//!   tailwind        Blank + Tailwind CSS configured for styling
//!   three           Blank + three.js and carbon-three-renderer
//!
//! Examples:
//!   carbon init my-app                    # blank stack
//!   carbon init my-app --preset tailwind  # with Tailwind
//!   carbon init my-app --preset three     # with three.js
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
use std::fs;
use std::path::Path;
use std::time::Instant;

use crate::log;
use crate::paths::carbon_root;
use crate::spawn;

// Templates embedded at compile time.
const CARBON_TOML: &str = include_str!("../templates/carbon.toml.tmpl");
const PACKAGE_JSON: &str = include_str!("../templates/package.json.tmpl");
const COUNTER_TSX: &str = include_str!("../templates/counter.tsx");
const TSCONFIG_JSON: &str = include_str!("../templates/tsconfig.json");
const GITIGNORE: &str = include_str!("../templates/gitignore");

// Preset stacks
const PRESET_BLANK_TOML: &str = include_str!("../templates/preset-blank.toml.tmpl");
const PRESET_TAILWIND_TOML: &str = include_str!("../templates/preset-tailwind.toml.tmpl");
const PRESET_TAILWIND_PACKAGE: &str = include_str!("../templates/preset-tailwind-package.json.tmpl");
const PRESET_THREE_TOML: &str = include_str!("../templates/preset-three.toml.tmpl");
const PRESET_THREE_PACKAGE: &str = include_str!("../templates/preset-three-package.json.tmpl");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Preset {
    Blank,
    Tailwind,
    Three,
}

impl Preset {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "blank" => Some(Preset::Blank),
            "tailwind" | "tw" => Some(Preset::Tailwind),
            "three" | "3d" => Some(Preset::Three),
            _ => None,
        }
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
}

fn parse_args(rest: &[String]) -> InitArgs {
    let mut out = InitArgs {
        name: None,
        here: false,
        run: false,
        install: true,
        backend: "mini".to_string(),
        preset: Preset::Blank,
    };
    let mut i = 0;
    while i < rest.len() {
        let a = &rest[i];
        match a.as_str() {
            "--here" => out.here = true,
            "--run" | "--start" => out.run = true,
            "--no-install" => out.install = false,
            "--install" => out.install = true,
            "--backend" | "-b" => {
                i += 1;
                if i < rest.len() {
                    out.backend = rest[i].clone();
                }
            }
            "--preset" | "-p" => {
                i += 1;
                if i < rest.len() {
                    if let Some(preset) = Preset::parse(&rest[i]) {
                        out.preset = preset;
                    }
                }
            }
            s if s.starts_with("--backend=") => {
                out.backend = s["--backend=".len()..].to_string();
            }
            s if s.starts_with("--preset=") => {
                if let Some(preset) = Preset::parse(&s["--preset=".len()..]) {
                    out.preset = preset;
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
    let args = parse_args(rest);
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

    // Select templates based on preset
    let (carbon_toml_tmpl, package_json_tmpl) = match args.preset {
        Preset::Blank => (PRESET_BLANK_TOML, PACKAGE_JSON),
        Preset::Tailwind => (PRESET_TAILWIND_TOML, PRESET_TAILWIND_PACKAGE),
        Preset::Three => (PRESET_THREE_TOML, PRESET_THREE_PACKAGE),
    };

    // Materialize templates with the right backend tucked in.
    let carbon_toml = render(carbon_toml_tmpl, &slug, &display, &packages_rel)
        .replace("backend = \"mini\"", &format!("backend = \"{}\"", args.backend));
    let package_json = render(package_json_tmpl, &slug, &display, &packages_rel);
    let counter_tsx = render(COUNTER_TSX, &slug, &display, &packages_rel);
    let tsconfig = TSCONFIG_JSON.to_string();
    let gitignore = GITIGNORE.to_string();

    write_file(&target, "carbon.toml", &carbon_toml)?;
    write_file(&target, "package.json", &package_json)?;
    // Only write demo counter for backward compatibility; users can delete it
    write_file(&target, "App.tsx", &counter_tsx)?;
    write_file(&target, "tsconfig.json", &tsconfig)?;
    write_file(&target, ".gitignore", &gitignore)?;

    let scaffold_ms = t0.elapsed().as_secs_f64() * 1000.0;
    log::step(format!(
        "{} scaffolded in {} ({:.1} ms)",
        log::cyan(&slug),
        log::dim(&target.to_string_lossy()),
        scaffold_ms,
    ));

    if args.install {
        log::step(log::dim("running bun install…"));
        let code = spawn::run("bun", ["install"], Some(&target))?;
        if code != 0 {
            log::warn(format!(
                "bun install exited {} — you may need to run it manually",
                code
            ));
        }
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

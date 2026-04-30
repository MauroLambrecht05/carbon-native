//! `carbon plugin <subcommand>` — manage native Carbon plugins.
//!
//! Subcommands:
//!   * `new <name> [--lang rust|zig]`  — scaffold a plugin project.
//!   * `build [--release]`             — `cargo build` / `zig build` in CWD.
//!   * `install [name]`                — copy the built shared lib into the
//!                                       host app's plugins/ directory and
//!                                       add a stanza to its `carbon.toml`.
//!   * `list`                          — list installed plugins for the
//!                                       current app.
//!   * `info <name>`                   — print a plugin's manifest (parsed
//!                                       from its `carbon-plugin.toml`).
//!
//! Templates for `new` are `include_str!`-embedded so this command does no
//! template IO at runtime — same pattern as `init`.

use anyhow::{anyhow, bail, Result};
use std::fs;
use std::path::{Path, PathBuf};

use crate::log;
use crate::paths::carbon_root;
use crate::spawn;

// ── Embedded templates ───────────────────────────────────────────────────

const RUST_CARGO_TOML: &str =
    include_str!("../../../../packages/carbon-sdk/rust/templates/plugin/Cargo.toml.tmpl");
const RUST_LIB_RS: &str =
    include_str!("../../../../packages/carbon-sdk/rust/templates/plugin/src/lib.rs.tmpl");
const RUST_PLUGIN_TOML: &str =
    include_str!("../../../../packages/carbon-sdk/rust/templates/plugin/carbon-plugin.toml.tmpl");

const ZIG_BUILD_ZIG: &str =
    include_str!("../../../../packages/carbon-sdk/zig/templates/plugin/build.zig.tmpl");
const ZIG_BUILD_ZON: &str =
    include_str!("../../../../packages/carbon-sdk/zig/templates/plugin/build.zig.zon.tmpl");
const ZIG_MAIN_ZIG: &str =
    include_str!("../../../../packages/carbon-sdk/zig/templates/plugin/src/main.zig.tmpl");
const ZIG_PLUGIN_TOML: &str =
    include_str!("../../../../packages/carbon-sdk/zig/templates/plugin/carbon-plugin.toml.tmpl");

// ── Entry ────────────────────────────────────────────────────────────────

pub fn run(rest: &[String]) -> Result<i32> {
    let sub = rest.get(0).cloned().unwrap_or_default();
    let tail: Vec<String> = rest.iter().skip(1).cloned().collect();
    match sub.as_str() {
        "new" => cmd_new(&tail),
        "build" => cmd_build(&tail),
        "install" => cmd_install(&tail),
        "list" => cmd_list(&tail),
        "info" => cmd_info(&tail),
        "" | "help" | "--help" | "-h" => {
            print_help();
            Ok(0)
        }
        other => {
            log::error(format!("unknown plugin subcommand: {}", other));
            print_help();
            Ok(1)
        }
    }
}

fn print_help() {
    let body = "carbon plugin — manage native Carbon plugins\n\n\
        Usage:\n\
        \x20 carbon plugin new <name> [--lang rust|zig]\n\
        \x20 carbon plugin build [--release]\n\
        \x20 carbon plugin install [name]\n\
        \x20 carbon plugin list\n\
        \x20 carbon plugin info <name>\n\n\
        Examples:\n\
        \x20 $ carbon plugin new my-thing --lang rust\n\
        \x20 $ cd my-thing && carbon plugin build --release\n\
        \x20 $ carbon plugin install\n";
    println!("{}", body);
}

// ── Helpers ──────────────────────────────────────────────────────────────

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Lang {
    Rust,
    Zig,
}
impl Lang {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "rust" | "rs" => Some(Lang::Rust),
            "zig" => Some(Lang::Zig),
            _ => None,
        }
    }
}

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
        "carbon-plugin".into()
    } else {
        out
    }
}

fn render(template: &str, replacements: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (k, v) in replacements {
        out = out.replace(k, v);
    }
    out
}

fn forward_slashes(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Path from `from_dir` to `to_dir` using forward slashes (works in
/// Cargo.toml / build.zig.zon on Windows).
fn relative_forward(from_dir: &Path, to_dir: &Path) -> Result<String> {
    let from_components: Vec<_> = from_dir.components().collect();
    let to_components: Vec<_> = to_dir.components().collect();
    let mut common = 0;
    while common < from_components.len()
        && common < to_components.len()
        && from_components[common] == to_components[common]
    {
        common += 1;
    }
    let ups = from_components.len() - common;
    let mut s = String::new();
    if ups == 0 && common == to_components.len() {
        return Ok(".".into());
    }
    for i in 0..ups {
        if i > 0 {
            s.push('/');
        }
        s.push_str("..");
    }
    for c in to_components.iter().skip(common) {
        if !s.is_empty() {
            s.push('/');
        }
        s.push_str(&c.as_os_str().to_string_lossy());
    }
    Ok(s.replace('\\', "/"))
}

/// Find the host carbon app — the nearest ancestor of CWD containing `carbon.toml`.
fn find_host_app() -> Option<PathBuf> {
    let mut cur = std::env::current_dir().ok()?;
    loop {
        if cur.join("carbon.toml").is_file() {
            return Some(cur);
        }
        cur = cur.parent()?.to_path_buf();
    }
}

// ── new ──────────────────────────────────────────────────────────────────

#[derive(Debug)]
struct NewArgs {
    name: Option<String>,
    lang: Lang,
}

fn parse_new_args(rest: &[String]) -> NewArgs {
    let mut out = NewArgs { name: None, lang: Lang::Rust };
    let mut i = 0;
    while i < rest.len() {
        let a = &rest[i];
        match a.as_str() {
            "--lang" | "-l" => {
                i += 1;
                if i < rest.len() {
                    if let Some(l) = Lang::parse(&rest[i]) {
                        out.lang = l;
                    }
                }
            }
            s if s.starts_with("--lang=") => {
                if let Some(l) = Lang::parse(&s["--lang=".len()..]) {
                    out.lang = l;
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

fn cmd_new(rest: &[String]) -> Result<i32> {
    let args = parse_new_args(rest);
    let raw_name = match args.name {
        Some(n) => n,
        None => {
            log::error("plugin new requires a name. Try: carbon plugin new my-thing");
            return Ok(1);
        }
    };
    let slug = slugify(&raw_name);
    let crate_name = slug.replace('-', "_"); // for Cargo crate-name conventions / Zig
    let cwd = std::env::current_dir().map_err(|e| anyhow!("cwd: {}", e))?;
    let target = cwd.join(&slug);
    if target.exists() {
        let empty = fs::read_dir(&target)
            .map(|mut it| it.next().is_none())
            .unwrap_or(false);
        if !empty {
            log::error(format!("{} already exists and is not empty", target.display()));
            return Ok(1);
        }
    }
    fs::create_dir_all(&target)?;
    fs::create_dir_all(target.join("src"))?;

    let root = carbon_root();
    let sdk_root = root.join("packages").join("carbon-sdk");

    match args.lang {
        Lang::Rust => {
            let sdk_path_rel = relative_forward(&target, &sdk_root.join("rust"))?;
            let cargo_toml = render(
                RUST_CARGO_TOML,
                &[("@@NAME@@", &slug), ("@@SDK_PATH@@", &sdk_path_rel)],
            );
            let lib_rs = render(
                RUST_LIB_RS,
                &[("@@NAME@@", &crate_name)],
            );
            let plugin_toml = render(RUST_PLUGIN_TOML, &[("@@NAME@@", &slug)]);
            fs::write(target.join("Cargo.toml"), cargo_toml)?;
            fs::write(target.join("src").join("lib.rs"), lib_rs)?;
            fs::write(target.join("carbon-plugin.toml"), plugin_toml)?;
        }
        Lang::Zig => {
            let sdk_path_rel = relative_forward(&target, &sdk_root.join("zig"))?;
            let build_zig = render(ZIG_BUILD_ZIG, &[("@@NAME@@", &slug)]);
            let build_zon = render(
                ZIG_BUILD_ZON,
                &[("@@NAME@@", &slug), ("@@SDK_PATH@@", &sdk_path_rel)],
            );
            let main_zig = render(ZIG_MAIN_ZIG, &[("@@NAME@@", &crate_name)]);
            let plugin_toml = render(ZIG_PLUGIN_TOML, &[("@@NAME@@", &slug)]);
            fs::write(target.join("build.zig"), build_zig)?;
            fs::write(target.join("build.zig.zon"), build_zon)?;
            fs::write(target.join("src").join("main.zig"), main_zig)?;
            fs::write(target.join("carbon-plugin.toml"), plugin_toml)?;
        }
    }

    log::success(format!(
        "{} scaffolded at {}",
        log::cyan(&slug),
        log::dim(&forward_slashes(&target))
    ));
    let next = match args.lang {
        Lang::Rust => format!(
            "cd {} && carbon plugin build --release && carbon plugin install",
            slug
        ),
        Lang::Zig => format!(
            "cd {} && zig build && carbon plugin install",
            slug
        ),
    };
    log::info(format!("{} {}", log::dim("next:"), next));
    Ok(0)
}

// ── build ────────────────────────────────────────────────────────────────

fn cmd_build(rest: &[String]) -> Result<i32> {
    let cwd = std::env::current_dir().map_err(|e| anyhow!("cwd: {}", e))?;
    let release = rest.iter().any(|a| a == "--release" || a == "-r");

    if cwd.join("Cargo.toml").is_file() {
        let mut args: Vec<&str> = vec!["build"];
        if release {
            args.push("--release");
        }
        let code = spawn::run("cargo", args, Some(&cwd))?;
        if code == 0 {
            log::success(format!("plugin built ({})", if release { "release" } else { "debug" }));
        }
        return Ok(code);
    }
    if cwd.join("build.zig").is_file() {
        let mut args: Vec<&str> = vec!["build"];
        if release {
            args.push("-Doptimize=ReleaseFast");
        }
        let code = spawn::run("zig", args, Some(&cwd))?;
        if code == 0 {
            log::success("plugin built (zig)");
        }
        return Ok(code);
    }
    bail!("no Cargo.toml or build.zig found in {}", cwd.display());
}

/// Compute the path to the built shared library based on the project layout.
/// Returns (path, plugin_name).
fn locate_built_artifact(plugin_dir: &Path) -> Result<(PathBuf, String)> {
    // Read the carbon-plugin.toml for canonical name + language.
    let manifest_path = plugin_dir.join("carbon-plugin.toml");
    let manifest = if manifest_path.is_file() {
        fs::read_to_string(&manifest_path).ok()
    } else {
        None
    };
    let (name, language) = match manifest.as_deref() {
        Some(text) => parse_manifest_kv(text),
        None => {
            // Fall back to directory name + language from build files.
            let dir_name = plugin_dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("plugin")
                .to_string();
            let lang = if plugin_dir.join("Cargo.toml").is_file() {
                "rust".to_string()
            } else if plugin_dir.join("build.zig").is_file() {
                "zig".to_string()
            } else {
                bail!("no plugin manifest found and no recognizable build file");
            };
            (dir_name, lang)
        }
    };

    let crate_name = name.replace('-', "_");
    let lib_filename = if cfg!(windows) {
        format!("{}.dll", crate_name)
    } else if cfg!(target_os = "macos") {
        format!("lib{}.dylib", crate_name)
    } else {
        format!("lib{}.so", crate_name)
    };

    let candidates: Vec<PathBuf> = match language.as_str() {
        "rust" => vec![
            plugin_dir.join("target").join("release").join(&lib_filename),
            plugin_dir.join("target").join("debug").join(&lib_filename),
        ],
        "zig" => vec![
            plugin_dir.join("zig-out").join("lib").join(&lib_filename),
            plugin_dir.join("zig-out").join("bin").join(&lib_filename),
        ],
        other => bail!("unknown plugin language: {}", other),
    };
    for c in &candidates {
        if c.is_file() {
            return Ok((c.clone(), name));
        }
    }
    bail!(
        "no built artifact found for {}; tried: {}",
        name,
        candidates
            .iter()
            .map(|p| forward_slashes(p))
            .collect::<Vec<_>>()
            .join(", ")
    );
}

/// Tiny KV parser that pulls `name = "..."` and `language = "..."` from the
/// plugin's manifest TOML without dragging the toml crate's full pipeline
/// in. Manifest TOML is small and this gives us fewer surprises.
fn parse_manifest_kv(text: &str) -> (String, String) {
    let mut name = String::from("plugin");
    let mut language = String::from("rust");
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim();
            let v = v.trim().trim_matches('"');
            match k {
                "name" => name = v.to_string(),
                "language" => language = v.to_string(),
                _ => {}
            }
        }
    }
    (name, language)
}

// ── install ──────────────────────────────────────────────────────────────

fn cmd_install(rest: &[String]) -> Result<i32> {
    let cwd = std::env::current_dir().map_err(|e| anyhow!("cwd: {}", e))?;
    // Optional positional: a path to a plugin dir (defaults to CWD).
    let plugin_dir = rest
        .iter()
        .find(|a| !a.starts_with('-'))
        .map(|s| cwd.join(s))
        .unwrap_or_else(|| cwd.clone());

    let (artifact, plugin_name) = locate_built_artifact(&plugin_dir)?;

    // Find the host app (carbon.toml) by walking up from CWD.
    let host = find_host_app().ok_or_else(|| {
        anyhow!(
            "no carbon.toml found from {} upward — `install` needs to know which app to install into",
            cwd.display()
        )
    })?;
    let plugins_dir = host.join("plugins");
    fs::create_dir_all(&plugins_dir)?;
    let dest = plugins_dir.join(
        artifact
            .file_name()
            .ok_or_else(|| anyhow!("artifact has no filename"))?,
    );
    fs::copy(&artifact, &dest)
        .map_err(|e| anyhow!("copy {} -> {}: {}", artifact.display(), dest.display(), e))?;

    // Add (or update) the host's `carbon.toml [plugins]` block.
    let toml_path = host.join("carbon.toml");
    let original = fs::read_to_string(&toml_path).unwrap_or_default();
    let rel = format!(
        "./plugins/{}",
        dest.file_name().unwrap().to_string_lossy()
    );
    let updated = upsert_plugin_entry(&original, &plugin_name, &rel);
    fs::write(&toml_path, updated)?;

    log::success(format!(
        "{} installed → {}",
        log::cyan(&plugin_name),
        log::dim(&forward_slashes(&dest))
    ));
    log::info(format!(
        "{} added [plugins] {} = \"{}\" to {}",
        log::dim("·"),
        plugin_name,
        rel,
        forward_slashes(&toml_path)
    ));
    Ok(0)
}

/// Insert or update a `[plugins] <name> = "<path>"` line in carbon.toml.
/// Preserves all other content. Crude TOML manipulation rather than a full
/// parse → emit (which would reorder comments and quoting). The host
/// carbon.toml is small and human-edited; this is the right trade.
fn upsert_plugin_entry(original: &str, name: &str, rel_path: &str) -> String {
    let key_line = format!("{} = \"{}\"", name, rel_path);
    let mut lines: Vec<String> = original.lines().map(|s| s.to_string()).collect();

    // Find [plugins] section bounds.
    let mut plugins_idx: Option<usize> = None;
    for (i, l) in lines.iter().enumerate() {
        if l.trim() == "[plugins]" {
            plugins_idx = Some(i);
            break;
        }
    }
    if let Some(start) = plugins_idx {
        // Walk forward until next [section] or EOF, looking for an existing
        // entry with this name.
        let mut end = lines.len();
        for j in (start + 1)..lines.len() {
            let t = lines[j].trim();
            if t.starts_with('[') && t.ends_with(']') {
                end = j;
                break;
            }
        }
        let prefix = format!("{} =", name);
        for j in (start + 1)..end {
            if lines[j].trim_start().starts_with(&prefix) {
                lines[j] = key_line;
                return lines.join("\n");
            }
        }
        // Insert just before `end`.
        lines.insert(end, key_line);
        return lines.join("\n");
    }
    // No section — append it.
    let mut out = if original.is_empty() || original.ends_with('\n') {
        original.to_string()
    } else {
        format!("{}\n", original)
    };
    out.push_str("\n[plugins]\n");
    out.push_str(&key_line);
    out.push('\n');
    out
}

// ── list ─────────────────────────────────────────────────────────────────

fn cmd_list(_rest: &[String]) -> Result<i32> {
    let host = find_host_app().ok_or_else(|| anyhow!("no carbon.toml found above CWD"))?;
    let plugins_section = read_plugins_section(&host.join("carbon.toml"));
    if plugins_section.is_empty() {
        log::info(format!("no plugins installed in {}", forward_slashes(&host)));
        return Ok(0);
    }
    log::info(format!("plugins for {}:", forward_slashes(&host)));
    for (name, path) in &plugins_section {
        let abs = host.join(path);
        let exists_marker = if abs.is_file() { "" } else { " (missing)" };
        println!("  {} -> {}{}", name, path, exists_marker);
    }
    Ok(0)
}

fn read_plugins_section(toml_path: &Path) -> Vec<(String, String)> {
    let text = match fs::read_to_string(toml_path) {
        Ok(t) => t,
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    let mut in_section = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_section = trimmed == "[plugins]";
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            let val = v.trim().trim_matches('"');
            if !key.is_empty() && !val.is_empty() && !key.starts_with('#') {
                out.push((key.to_string(), val.to_string()));
            }
        }
    }
    out
}

// ── info ─────────────────────────────────────────────────────────────────

fn cmd_info(rest: &[String]) -> Result<i32> {
    let name = rest
        .iter()
        .find(|a| !a.starts_with('-'))
        .cloned()
        .ok_or_else(|| anyhow!("info requires a plugin name"))?;
    // Look in: (a) host app's plugins/ via [plugins] in carbon.toml,
    //          (b) CWD/<name>/carbon-plugin.toml (developer-side).
    if let Some(host) = find_host_app() {
        let plugins = read_plugins_section(&host.join("carbon.toml"));
        if let Some((_, rel)) = plugins.iter().find(|(n, _)| *n == name) {
            let abs = host.join(rel);
            println!("[installed]");
            println!("  path: {}", forward_slashes(&abs));
            // Try sibling carbon-plugin.toml — when developers ran
            // `install` from a workspace they kept their plugin source.
            let sibling = abs.parent().map(|p| p.join("carbon-plugin.toml"));
            if let Some(p) = sibling.filter(|p| p.is_file()) {
                if let Ok(t) = fs::read_to_string(&p) {
                    println!("---");
                    println!("{}", t);
                }
            }
            return Ok(0);
        }
    }
    // Fallback: developer-side lookup.
    let manifest = std::env::current_dir()?.join(&name).join("carbon-plugin.toml");
    if manifest.is_file() {
        let t = fs::read_to_string(&manifest)?;
        println!("[source]");
        println!("  path: {}", forward_slashes(&manifest));
        println!("---");
        println!("{}", t);
        return Ok(0);
    }
    log::error(format!("no plugin named {} found", name));
    Ok(1)
}

//! `carbon build` — same surface as the TS version. Uses the cache; on hit
//! does pure-Rust work (~hash + read JSON + log). On miss shells out to
//! `bun cli/src/index.ts build --internal-skip-cache <args>` so the JS
//! bundling pipeline runs as before. After bun returns we re-read the cache
//! file (the bun side wrote it) — no double work.

use anyhow::{bail, Result};
use std::path::{Path, PathBuf};

/// Canonicalize a path but strip Windows' `\\?\` UNC verbatim prefix, which
/// confuses tools like bun that do their own path-shape checks. On non-Windows
/// this is just a regular canonicalize.
pub fn canonicalize_no_unc(p: &Path) -> PathBuf {
    let abs = match p.canonicalize() {
        Ok(a) => a,
        Err(_) => return p.to_path_buf(),
    };
    #[cfg(windows)]
    {
        let s = abs.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            // Don't strip true UNC paths (\\?\UNC\server\share\…); only the
            // drive-letter form.
            if !stripped.starts_with("UNC\\") {
                return PathBuf::from(stripped.to_string());
            }
        }
    }
    abs
}

use crate::cache::{
    artifacts_exist, compute_cache_key, read_cache,
};
use crate::config;
use crate::log;
use crate::paths::{carbon_root, runtime_binary_exists, runtime_binary_path, Backend};
use crate::spawn;

#[derive(Debug, Default)]
pub struct BuildArgs {
    pub project_dir: PathBuf,
    pub runtime_override: Option<String>,
    pub force: bool,
}

/// Parse the `rest` arg list (flags after `build`) the same way the TS
/// `parseArgs` does — single-pass, supports `-r/--runtime` (separate or
/// `--runtime=`), `-f/--force/--no-cache`, and a positional project dir.
pub fn parse_args(rest: &[String]) -> BuildArgs {
    let mut out = BuildArgs {
        project_dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        runtime_override: None,
        force: false,
    };
    let mut i = 0;
    while i < rest.len() {
        let a = &rest[i];
        if a == "--runtime" || a == "-r" {
            i += 1;
            if i < rest.len() {
                out.runtime_override = Some(rest[i].clone());
            }
        } else if let Some(v) = a.strip_prefix("--runtime=") {
            out.runtime_override = Some(v.to_string());
        } else if a == "--force" || a == "--no-cache" || a == "-f" {
            out.force = true;
        } else if !a.starts_with('-') {
            out.project_dir = PathBuf::from(a);
        }
        i += 1;
    }
    out
}

pub fn run(rest: &[String]) -> Result<i32> {
    let args = parse_args(rest);
    run_with_args(&args, /*spawn_runtime=*/ false)
}

/// Shared core. `spawn_runtime` controls whether to launch the runtime after
/// a successful build (true for `carbon run`).
pub fn run_with_args(args: &BuildArgs, spawn_runtime: bool) -> Result<i32> {
    let project_dir = canonicalize_no_unc(&args.project_dir);

    let cfg = config::load(&project_dir)?;
    let backend = match args.runtime_override.as_deref() {
        Some(s) => match Backend::from_str(s) {
            Some(b) => b,
            None => {
                log::error(format!(r#"Unknown runtime: "{}". Valid: webview2, mini, verso."#, s));
                return Ok(1);
            }
        },
        None => cfg.backend,
    };

    let header = if spawn_runtime {
        format!(
            "{} — app {} v{} on {} backend",
            log::bold("carbon run"),
            log::cyan(&cfg.app_name),
            cfg.app_version,
            log::magenta(backend.as_str()),
        )
    } else {
        format!(
            "{} — app {} on {} backend",
            log::bold("carbon build"),
            log::cyan(&cfg.app_name),
            log::magenta(backend.as_str()),
        )
    };
    log::info(header);

    let root = carbon_root();

    // Ensure runtime binary exists. If not, defer to bun: cargo build is what
    // the TS CLI does and we don't want to duplicate that here.
    if !runtime_binary_exists(&root, backend) {
        log::step(format!(
            "runtime binary not built — running cargo build --release for {}…",
            log::bold(backend.as_str())
        ));
        let dir = crate::paths::runtime_cargo_dir(&root, backend);
        let code = spawn::run("cargo", ["build", "--release"], Some(&dir))?;
        if code != 0 {
            bail!("cargo build for {} failed (exit {})", backend.as_str(), code);
        }
    }

    // Cache check — do this in pure Rust on the hot path.
    let t0 = std::time::Instant::now();
    let key = compute_cache_key(&project_dir, backend, cfg.bytecode, &root)?;
    let t_hash_ms = t0.elapsed().as_secs_f64() * 1000.0;
    if std::env::var("CARBON_DEBUG_CACHEKEY").is_ok() {
        eprintln!("[carbon-rust] computed key: {} ({:.2} ms hash)", key, t_hash_ms);
    }

    let cache_hit = if !args.force {
        if let Some(prev) = read_cache(&project_dir) {
            prev.key == key && artifacts_exist(&project_dir, &prev.artifacts)
        } else {
            false
        }
    } else {
        false
    };

    if cache_hit {
        log::step(format!(
            "{} (key {}, {:.0} ms hash) — skipping rebuild",
            log::green("cache hit"),
            &key[..12.min(key.len())],
            t_hash_ms,
        ));
    } else {
        // Cache miss: shell out to bun for the actual build pipeline.
        // We pass `--internal-skip-cache` so the bun side bypasses its own
        // cache check (we already failed it). The bun side will re-compute
        // and re-write the cache file in our format.
        let cli_src = root.join("cli").join("src").join("index.ts");
        let mut bun_args: Vec<String> = vec![
            cli_src.to_string_lossy().to_string(),
            "build".to_string(),
        ];
        if args.force {
            bun_args.push("--force".to_string());
        }
        if let Some(rt) = &args.runtime_override {
            bun_args.push("--runtime".to_string());
            bun_args.push(rt.clone());
        }
        bun_args.push(project_dir.to_string_lossy().to_string());

        let code = spawn::run("bun", bun_args.iter().map(|s| s.as_str()), None)?;
        if code != 0 {
            bail!("bun build pipeline failed (exit {})", code);
        }
    }

    if !spawn_runtime {
        log::success("build complete");
        log::step(format!(
            "runtime: {}",
            log::dim(&runtime_binary_path(&root, backend).to_string_lossy())
        ));
        log::step(format!(
            "bundle:  {}",
            log::dim(&format!("{}/dist", project_dir.display()))
        ));
        return Ok(0);
    }

    // `carbon run`: spawn the runtime, wait, propagate exit code.
    let exe = runtime_binary_path(&root, backend);
    log::info("launching runtime…");
    log::step(log::dim(&exe.to_string_lossy()));
    println!();

    let mut child = spawn::start(
        &exe.to_string_lossy(),
        [project_dir.to_string_lossy().to_string()],
        None,
    )?;
    let status = child.wait()?;
    Ok(status.code().unwrap_or(0))
}

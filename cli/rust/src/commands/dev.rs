//! `carbon dev` — watch the project tree and trigger rebuilds.
//!
//! Mirrors `cli/src/commands/dev.ts`:
//!   - HMR backends (just `mini` for now): spawn runtime once with `--dev`,
//!     trigger rebuild on change; the runtime's own bundle watcher reloads
//!     the new artifact in-process.
//!   - Other backends: kill + respawn dance on each rebuild.
//!
//! For the actual rebuild we shell out to `bun cli/src/index.ts build` so the
//! bundler runs there. The Rust side handles arg-parse, watch, debounce, and
//! cheap cache-key change detection.

use anyhow::{bail, Result};
use notify::{
    event::{AccessKind, EventKind, ModifyKind},
    Event, RecommendedWatcher, RecursiveMode, Watcher,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::cache::compute_cache_key;
use crate::config;
use crate::log;
use crate::paths::{carbon_root, runtime_binary_exists, runtime_binary_path, Backend};
use crate::spawn;

const HMR_BACKENDS: &[Backend] = &[Backend::Mini];

#[derive(Debug)]
struct DevArgs {
    project_dir: PathBuf,
    runtime_override: Option<String>,
    debounce_ms: u64,
}

fn parse_args(rest: &[String]) -> DevArgs {
    let mut out = DevArgs {
        project_dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        runtime_override: None,
        debounce_ms: 50,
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
        } else if a == "--debounce" {
            i += 1;
            if i < rest.len() {
                if let Ok(n) = rest[i].parse::<u64>() {
                    out.debounce_ms = n;
                }
            }
        } else if !a.starts_with('-') {
            out.project_dir = PathBuf::from(a);
        }
        i += 1;
    }
    out
}

fn skip_dirs() -> &'static [&'static str] {
    &["node_modules", "dist", ".carbon-cache", "target", ".git"]
}

fn should_ignore(path: &Path, project_dir: &Path) -> bool {
    let rel = match path.strip_prefix(project_dir) {
        Ok(r) => r,
        Err(_) => return false,
    };
    let s = rel.to_string_lossy().replace('\\', "/");
    if s.ends_with(".carbon-cache.json") {
        return true;
    }
    let skip: HashSet<&'static str> = skip_dirs().iter().copied().collect();
    for component in s.split('/') {
        if skip.contains(component) {
            return true;
        }
    }
    false
}

pub fn run(rest: &[String]) -> Result<i32> {
    let args = parse_args(rest);
    let project_dir = crate::commands::build::canonicalize_no_unc(&args.project_dir);

    let cfg = config::load(&project_dir)?;
    let backend = match args.runtime_override.as_deref() {
        Some(s) => match Backend::from_str(s) {
            Some(b) => b,
            None => {
                log::error(format!(
                    r#"Unknown runtime: "{}". Valid: webview2, mini, verso."#,
                    s
                ));
                return Ok(1);
            }
        },
        None => cfg.backend,
    };

    log::info(format!(
        "{} — app {} on {} backend",
        log::bold("carbon dev"),
        log::cyan(&cfg.app_name),
        log::magenta(backend.as_str()),
    ));

    let root = carbon_root();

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

    // Initial build (use cache).
    let initial = crate::commands::build::BuildArgs {
        project_dir: project_dir.clone(),
        runtime_override: args.runtime_override.clone(),
        force: false,
    };
    let code = crate::commands::build::run_with_args(&initial, false)?;
    if code != 0 {
        return Ok(code);
    }

    let use_hmr = HMR_BACKENDS.contains(&backend);
    let exe = runtime_binary_path(&root, backend);
    let proc: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
    let reload_in_flight = Arc::new(AtomicBool::new(false));

    // Spawn the runtime.
    let launch_args: Vec<String> = if use_hmr {
        vec![project_dir.to_string_lossy().to_string(), "--dev".to_string()]
    } else {
        vec![project_dir.to_string_lossy().to_string()]
    };
    log::info(if use_hmr {
        log::dim("launching runtime (in-process HMR enabled)…")
    } else {
        log::dim("launching runtime…")
    });
    let child = spawn::start(&exe.to_string_lossy(), launch_args.iter(), None)?;
    *proc.lock().unwrap() = Some(child);

    // Set up the file watcher.
    let (tx, rx): (_, Receiver<notify::Result<Event>>) = channel();
    let mut watcher: RecommendedWatcher = notify::recommended_watcher(tx)
        .map_err(|e| anyhow::anyhow!("create watcher: {}", e))?;
    watcher
        .watch(&project_dir, RecursiveMode::Recursive)
        .map_err(|e| anyhow::anyhow!("watch {}: {}", project_dir.display(), e))?;

    let mut last_key = compute_cache_key(&project_dir, backend, cfg.bytecode, &root)
        .unwrap_or_default();
    let mut last_reload = Instant::now() - Duration::from_secs(60);
    let debounce = Duration::from_millis(args.debounce_ms);

    loop {
        // Block waiting for an event.
        let evt = match rx.recv() {
            Ok(Ok(e)) => e,
            Ok(Err(_)) => continue,
            Err(_) => break,
        };

        // Filter relevant events: only modify/create/remove.
        let interesting = matches!(
            evt.kind,
            EventKind::Create(_)
                | EventKind::Modify(ModifyKind::Data(_))
                | EventKind::Modify(ModifyKind::Name(_))
                | EventKind::Modify(ModifyKind::Any)
                | EventKind::Modify(ModifyKind::Other)
                | EventKind::Remove(_)
                | EventKind::Access(AccessKind::Close(_))
        );
        if !interesting {
            continue;
        }
        if evt.paths.iter().all(|p| should_ignore(p, &project_dir)) {
            continue;
        }

        // Drain any pile-up so we coalesce bursts into a single rebuild.
        loop {
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(_) => continue,
                Err(_) => break,
            }
        }

        let elapsed = last_reload.elapsed();
        if elapsed < debounce {
            std::thread::sleep(debounce - elapsed);
        }
        last_reload = Instant::now();

        // Cheap content-change check.
        let current_key = match compute_cache_key(&project_dir, backend, cfg.bytecode, &root) {
            Ok(k) => k,
            Err(e) => {
                log::warn(format!("hash failed: {}", e));
                continue;
            }
        };
        if current_key == last_key {
            continue;
        }
        last_key = current_key;

        if reload_in_flight.swap(true, Ordering::SeqCst) {
            // Already rebuilding — skip; drain.
            continue;
        }

        log::info(log::dim("source change detected — rebuilding…"));
        let t0 = Instant::now();
        // Force-rebuild via bun (skip Rust's cache-hit short-circuit).
        let cli_src = root.join("cli").join("src").join("index.ts");
        let mut bun_args: Vec<String> = vec![
            cli_src.to_string_lossy().to_string(),
            "build".to_string(),
            "--force".to_string(),
        ];
        if let Some(rt) = &args.runtime_override {
            bun_args.push("--runtime".to_string());
            bun_args.push(rt.clone());
        }
        bun_args.push(project_dir.to_string_lossy().to_string());

        let rc = spawn::run("bun", bun_args.iter().map(|s| s.as_str()), None);
        let build_ms = t0.elapsed().as_secs_f64() * 1000.0;
        match rc {
            Ok(0) => {}
            Ok(c) => {
                log::error(format!("build failed (exit {})", c));
                reload_in_flight.store(false, Ordering::SeqCst);
                continue;
            }
            Err(e) => {
                log::error(format!("build failed: {}", e));
                reload_in_flight.store(false, Ordering::SeqCst);
                continue;
            }
        }

        if use_hmr {
            log::info(log::dim(&format!(
                "rebuilt in {:.0} ms — runtime will hot-reload",
                build_ms
            )));
        } else {
            // Kill + respawn.
            let mut p = proc.lock().unwrap();
            if let Some(child) = p.as_mut() {
                let _ = child.kill();
                let _ = child.wait();
            }
            let new_args: Vec<String> = vec![project_dir.to_string_lossy().to_string()];
            match spawn::start(&exe.to_string_lossy(), new_args.iter(), None) {
                Ok(c) => *p = Some(c),
                Err(e) => log::error(format!("respawn failed: {}", e)),
            }
        }

        reload_in_flight.store(false, Ordering::SeqCst);
    }

    Ok(0)
}

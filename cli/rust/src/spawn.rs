//! Process-spawning helpers. Mirrors `cli/src/spawn.ts` semantics:
//!   - inherit stdio (so the child writes directly to our terminal)
//!   - wait for completion, propagate exit code
//!
//! On Windows we resolve programs via PATH+PATHEXT manually (so `bun` finds
//! `bun.cmd`), then exec the resolved path. This avoids invoking `cmd.exe`,
//! which has its own quoting hazards. For `.cmd`/`.bat` shims we *do* still
//! need to go through cmd.exe (Windows refuses to CreateProcess them
//! directly) — we hand-quote the args in that case.

use anyhow::{anyhow, Result};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[cfg(windows)]
fn resolve_program(program: &str) -> Option<PathBuf> {
    use std::env;
    // If the input already includes a separator, treat as a literal path.
    if program.contains('/') || program.contains('\\') {
        let p = PathBuf::from(program);
        if p.is_file() {
            return Some(p);
        }
        return None;
    }
    let pathext = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    let exts: Vec<String> = pathext
        .split(';')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase())
        .collect();
    let has_ext = Path::new(program)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            let with_dot = format!(".{}", e.to_lowercase());
            exts.iter().any(|x| x == &with_dot)
        })
        .unwrap_or(false);
    let path = env::var_os("PATH").unwrap_or_default();
    for dir in env::split_paths(&path) {
        // Try PATHEXT-extension matches first (Windows behavior); only fall
        // back to bare-name match if the program already has a recognized
        // extension. This avoids picking up extensionless shell scripts
        // that CreateProcess can't actually execute.
        for ext in &exts {
            let with_ext = dir.join(format!("{}{}", program, ext));
            if with_ext.is_file() {
                return Some(with_ext);
            }
        }
        if has_ext {
            let bare = dir.join(program);
            if bare.is_file() {
                return Some(bare);
            }
        }
    }
    None
}

#[cfg(windows)]
fn is_shim(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()),
        Some(ref e) if e == "cmd" || e == "bat"
    )
}

#[cfg(windows)]
fn make_command<I, S>(program: &str, args: I, cwd: Option<&Path>) -> Result<Command>
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    use std::os::windows::process::CommandExt as _;

    let resolved = resolve_program(program)
        .ok_or_else(|| anyhow!("failed to spawn {}: program not found on PATH", program))?;
    let mut cmd = if is_shim(&resolved) {
        // Route .cmd/.bat through cmd.exe. Pass /D (no AutoRun), /S so cmd
        // strips outer quotes around the whole line, and /C, then build
        // ONE big argument that is the full command line — wrapped in
        // double-quotes and with each space-bearing token internally
        // double-quoted. With /S, cmd handles the outer pair correctly.
        let mut c = Command::new("cmd");
        c.raw_arg("/D");
        c.raw_arg("/S");
        c.raw_arg("/C");
        let mut line = String::from("\"");
        line.push_str(&quote_for_cmd(&resolved.to_string_lossy()));
        for a in args {
            line.push(' ');
            line.push_str(&quote_for_cmd(&a.as_ref().to_string_lossy()));
        }
        line.push('"');
        if std::env::var("CARBON_DEBUG_SPAWN").is_ok() {
            eprintln!("[carbon-rust] cmd /D /S /C {}", line);
        }
        c.raw_arg(line);
        c
    } else {
        let mut c = Command::new(resolved);
        c.args(args);
        c
    };
    if let Some(d) = cwd {
        cmd.current_dir(d);
    }
    cmd.stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    Ok(cmd)
}

#[cfg(windows)]
fn quote_for_cmd(s: &str) -> String {
    // Conservative: always double-quote, escape internal quotes by doubling.
    let escaped = s.replace('"', "\"\"");
    format!("\"{}\"", escaped)
}

#[cfg(not(windows))]
fn make_command<I, S>(program: &str, args: I, cwd: Option<&Path>) -> Result<Command>
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let mut cmd = Command::new(program);
    cmd.args(args);
    if let Some(d) = cwd {
        cmd.current_dir(d);
    }
    cmd.stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    Ok(cmd)
}

/// Spawn a command and wait for it. Returns the child's exit code (0 on
/// signaled processes for compatibility with the TS `code ?? 0`).
pub fn run<I, S>(program: &str, args: I, cwd: Option<&Path>) -> Result<i32>
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let mut cmd = make_command(program, args, cwd)?;
    let status = cmd
        .status()
        .map_err(|e| anyhow!("failed to spawn {}: {}", program, e))?;
    Ok(status.code().unwrap_or(0))
}

/// Spawn a command and return the handle (so the caller can attach signal
/// handlers / kill it). Stdio inherits.
pub fn start<I, S>(program: &str, args: I, cwd: Option<&Path>) -> Result<Child>
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let mut cmd = make_command(program, args, cwd)?;
    cmd.spawn()
        .map_err(|e| anyhow!("failed to spawn {}: {}", program, e))
}

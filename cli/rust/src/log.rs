//! Styled console output matching `cli/src/log.ts` (picocolors-equivalent).
//!
//! Symbols:
//!   info    -> cyan ›
//!   step    -> dim ·
//!   success -> green ✓
//!   warn    -> yellow !
//!   error   -> red ✗

use owo_colors::OwoColorize;
use std::io::{self, IsTerminal, Write};

/// True when ANSI styles should be emitted. Mirrors picocolors:
///   - honour FORCE_COLOR=1
///   - honour NO_COLOR / NODE_DISABLE_COLORS
///   - otherwise require TTY
pub fn color_enabled() -> bool {
    if std::env::var_os("FORCE_COLOR").is_some_and(|v| !v.is_empty() && v != "0") {
        return true;
    }
    if std::env::var_os("NO_COLOR").is_some() || std::env::var_os("NODE_DISABLE_COLORS").is_some() {
        return false;
    }
    io::stdout().is_terminal()
}

fn emit(prefix: &str, msg: &str, to_stderr: bool) {
    let line = format!("{} {}", prefix, msg);
    if to_stderr {
        let mut h = io::stderr().lock();
        let _ = writeln!(h, "{}", line);
    } else {
        let mut h = io::stdout().lock();
        let _ = writeln!(h, "{}", line);
    }
}

pub fn info(msg: impl AsRef<str>) {
    let prefix = if color_enabled() {
        format!("{}", "›".cyan())
    } else {
        "›".to_string()
    };
    emit(&prefix, msg.as_ref(), false);
}

pub fn step(msg: impl AsRef<str>) {
    if color_enabled() {
        let dot = format!("{}", "·".dimmed());
        let body = format!("{}", msg.as_ref().dimmed());
        emit(&dot, &body, false);
    } else {
        emit("·", msg.as_ref(), false);
    }
}

pub fn success(msg: impl AsRef<str>) {
    let prefix = if color_enabled() {
        format!("{}", "✓".green())
    } else {
        "✓".to_string()
    };
    emit(&prefix, msg.as_ref(), false);
}

pub fn warn(msg: impl AsRef<str>) {
    let prefix = if color_enabled() {
        format!("{}", "!".yellow())
    } else {
        "!".to_string()
    };
    emit(&prefix, msg.as_ref(), true);
}

pub fn error(msg: impl AsRef<str>) {
    let prefix = if color_enabled() {
        format!("{}", "✗".red())
    } else {
        "✗".to_string()
    };
    emit(&prefix, msg.as_ref(), true);
}

/// `c.bold` analogue.
pub fn bold(s: &str) -> String {
    if color_enabled() { format!("{}", s.bold()) } else { s.to_string() }
}
pub fn cyan(s: &str) -> String {
    if color_enabled() { format!("{}", s.cyan()) } else { s.to_string() }
}
pub fn magenta(s: &str) -> String {
    if color_enabled() { format!("{}", s.magenta()) } else { s.to_string() }
}
pub fn green(s: &str) -> String {
    if color_enabled() { format!("{}", s.green()) } else { s.to_string() }
}
pub fn dim(s: &str) -> String {
    if color_enabled() { format!("{}", s.dimmed()) } else { s.to_string() }
}
pub fn red(s: &str) -> String {
    if color_enabled() { format!("{}", s.red()) } else { s.to_string() }
}

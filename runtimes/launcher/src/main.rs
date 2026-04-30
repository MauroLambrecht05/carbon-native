use anyhow::{anyhow, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(serde::Serialize, serde::Deserialize, Debug)]
struct CurrentState {
    active_slot: String,
    previous_slot: Option<String>,
    in_progress_count: u32,
    last_successful_version: Option<String>,
    installation_id: String,
}

fn main() -> Result<()> {
    let exe_dir = std::env::current_exe()?
        .parent()
        .ok_or_else(|| anyhow!("Cannot determine exe directory"))?
        .to_path_buf();

    let current_toml_path = exe_dir.join("current.toml");

    let mut state = if current_toml_path.exists() {
        let content = fs::read_to_string(&current_toml_path)?;
        toml::from_str(&content)?
    } else {
        CurrentState {
            active_slot: "1.0.0".to_string(),
            previous_slot: None,
            in_progress_count: 0,
            last_successful_version: Some("1.0.0".to_string()),
            installation_id: uuid::Uuid::new_v4().to_string(),
        }
    };

    const CRASH_THRESHOLD: u32 = 3;

    if state.in_progress_count >= CRASH_THRESHOLD {
        if let Some(ref mut prev) = state.previous_slot {
            eprintln!(
                "[launcher] Crash detected (count={}, threshold={}). Rolling back to {}",
                state.in_progress_count, CRASH_THRESHOLD, prev
            );
            std::mem::swap(&mut state.active_slot, prev);
            state.in_progress_count = 0;
            save_state(&state, &current_toml_path)?;
        }
    }

    state.in_progress_count += 1;
    save_state(&state, &current_toml_path)?;

    let slots_dir = exe_dir.join("slots");
    let binary_path = if cfg!(windows) {
        slots_dir.join(&state.active_slot).join("carbon-mini.exe")
    } else {
        slots_dir.join(&state.active_slot).join("carbon-mini")
    };

    if !binary_path.exists() {
        return Err(anyhow!(
            "Binary not found at {}",
            binary_path.display()
        ));
    }

    let status = if cfg!(windows) {
        Command::new(&binary_path)
            .current_dir(&exe_dir)
            .status()?
    } else {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut cmd = Command::new(&binary_path);
        cmd.current_dir(&exe_dir);
        for arg in args {
            cmd.arg(arg);
        }
        cmd.status()?
    };

    if status.success() {
        state.last_successful_version = Some(state.active_slot.clone());
        state.in_progress_count = 0;
        save_state(&state, &current_toml_path)?;
    }

    std::process::exit(status.code().unwrap_or(1));
}

fn save_state(state: &CurrentState, path: &Path) -> Result<()> {
    let content = toml::to_string_pretty(state)?;
    fs::write(path, content)?;
    Ok(())
}

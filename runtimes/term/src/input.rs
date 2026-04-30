// Crossterm event loop on a worker thread, dispatching key events into the JS
// thread via a channel.
//
// Why a thread: crossterm's `event::read()` is blocking. We can't poll it from
// the rquickjs main thread without busy-looping or losing typing latency.
// One small thread blocks on `read()`, transforms the event into a
// JSON-serializable record, and forwards it through a channel that main.rs
// drains on each event-loop tick.

use crossterm::event::{
    self, Event as CtEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEventKind,
};
use serde::Serialize;
use std::sync::mpsc::{Receiver, Sender};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
pub struct InputEvent {
    /// Logical key name. Same set Ink emits via `useInput`'s `key` arg names
    /// (in our wire format we send a single string `key` plus a `mods`
    /// object). Examples: "a", "Enter", "ArrowUp", "Tab", "Escape".
    pub key: String,
    /// The user-facing character. For printable keys this is the typed
    /// character; for control keys (arrows, F-keys) it's the same as `key`.
    pub input: String,
    pub ctrl: bool,
    pub meta: bool,
    pub shift: bool,
    /// Convenience flags for the most common key types so JS doesn't have
    /// to string-compare in hot paths. Mirrors Ink's `key` object shape.
    pub return_key: bool,
    pub escape: bool,
    pub backspace: bool,
    pub tab: bool,
    pub up_arrow: bool,
    pub down_arrow: bool,
    pub left_arrow: bool,
    pub right_arrow: bool,
    pub page_up: bool,
    pub page_down: bool,
    pub delete: bool,
}

#[derive(Debug, Clone, Serialize)]
pub enum InputMsg {
    Key(InputEvent),
    Resize { cols: u16, rows: u16 },
}

/// Spawn the input-reader thread. Returns the receiver the main thread
/// drains. The thread exits silently when the channel sender is dropped
/// (i.e. process exit) — we treat the SendError as our shutdown signal.
pub fn spawn() -> Receiver<InputMsg> {
    let (tx, rx) = std::sync::mpsc::channel();
    let tx2: Sender<InputMsg> = tx.clone();
    thread::spawn(move || {
        loop {
            // Poll briefly so a process-shutdown doesn't hang on an
            // uninterruptible read(). 50 ms wake interval costs <0.01% CPU
            // when idle.
            match event::poll(Duration::from_millis(50)) {
                Ok(true) => {}
                Ok(false) => continue,
                Err(_) => break,
            }
            let ev = match event::read() {
                Ok(e) => e,
                Err(_) => break,
            };
            match ev {
                CtEvent::Key(k) => {
                    // Windows reports both Press and Release; we want Press only
                    // (matches Ink's behavior).
                    if k.kind == KeyEventKind::Release {
                        continue;
                    }
                    let parsed = parse_key(k);
                    if tx2.send(InputMsg::Key(parsed)).is_err() {
                        break;
                    }
                }
                CtEvent::Resize(cols, rows) => {
                    if tx2.send(InputMsg::Resize { cols, rows }).is_err() {
                        break;
                    }
                }
                CtEvent::Mouse(_) | CtEvent::Paste(_) | CtEvent::FocusGained
                | CtEvent::FocusLost => {
                    // Not surfaced in MVP. (Mouse + paste live behind opt-in
                    // crossterm features — not enabled in our Cargo.toml.)
                    let _ = MouseEventKind::Up; // silence "unused import" if features change
                }
            }
        }
        let _ = tx;
    });
    rx
}

fn parse_key(k: KeyEvent) -> InputEvent {
    let mods = k.modifiers;
    let ctrl = mods.contains(KeyModifiers::CONTROL);
    let meta = mods.contains(KeyModifiers::ALT) || mods.contains(KeyModifiers::SUPER);
    let shift = mods.contains(KeyModifiers::SHIFT);

    let mut ev = InputEvent {
        key: String::new(),
        input: String::new(),
        ctrl,
        meta,
        shift,
        return_key: false,
        escape: false,
        backspace: false,
        tab: false,
        up_arrow: false,
        down_arrow: false,
        left_arrow: false,
        right_arrow: false,
        page_up: false,
        page_down: false,
        delete: false,
    };
    match k.code {
        KeyCode::Char(c) => {
            ev.key = c.to_string();
            ev.input = c.to_string();
        }
        KeyCode::Enter => {
            ev.key = "Enter".into();
            ev.input = "\r".into();
            ev.return_key = true;
        }
        KeyCode::Esc => {
            ev.key = "Escape".into();
            ev.input = "\x1b".into();
            ev.escape = true;
        }
        KeyCode::Backspace => {
            ev.key = "Backspace".into();
            ev.input = "\x7f".into();
            ev.backspace = true;
        }
        KeyCode::Tab => {
            ev.key = "Tab".into();
            ev.input = "\t".into();
            ev.tab = true;
        }
        KeyCode::BackTab => {
            ev.key = "Tab".into();
            ev.input = "\t".into();
            ev.tab = true;
            ev.shift = true;
        }
        KeyCode::Up => {
            ev.key = "ArrowUp".into();
            ev.input = "ArrowUp".into();
            ev.up_arrow = true;
        }
        KeyCode::Down => {
            ev.key = "ArrowDown".into();
            ev.input = "ArrowDown".into();
            ev.down_arrow = true;
        }
        KeyCode::Left => {
            ev.key = "ArrowLeft".into();
            ev.input = "ArrowLeft".into();
            ev.left_arrow = true;
        }
        KeyCode::Right => {
            ev.key = "ArrowRight".into();
            ev.input = "ArrowRight".into();
            ev.right_arrow = true;
        }
        KeyCode::PageUp => {
            ev.key = "PageUp".into();
            ev.input = "PageUp".into();
            ev.page_up = true;
        }
        KeyCode::PageDown => {
            ev.key = "PageDown".into();
            ev.input = "PageDown".into();
            ev.page_down = true;
        }
        KeyCode::Home => {
            ev.key = "Home".into();
            ev.input = "Home".into();
        }
        KeyCode::End => {
            ev.key = "End".into();
            ev.input = "End".into();
        }
        KeyCode::Delete => {
            ev.key = "Delete".into();
            ev.input = "Delete".into();
            ev.delete = true;
        }
        KeyCode::Insert => {
            ev.key = "Insert".into();
            ev.input = "Insert".into();
        }
        KeyCode::F(n) => {
            ev.key = format!("F{}", n);
            ev.input = ev.key.clone();
        }
        KeyCode::Null => {}
        KeyCode::CapsLock | KeyCode::ScrollLock | KeyCode::NumLock | KeyCode::PrintScreen
        | KeyCode::Pause | KeyCode::Menu | KeyCode::KeypadBegin | KeyCode::Media(_)
        | KeyCode::Modifier(_) => {
            // Not bound through useInput.
        }
    }
    ev
}

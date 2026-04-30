//! Implementation bodies for the clipboard commands.
//!
//! `mod.rs` keeps the `impl Commands` block readable by delegating real
//! work to functions here. Group commands by topic — one file per logical
//! cluster — once you have more than a handful.

use nova::ext::Window;

use crate::plugin::State;
use crate::platform;
use crate::{Error, Result};

const MAX_CLIPBOARD_BYTES: usize = 8 * 1024 * 1024;

/// Read the current clipboard contents.
pub(super) async fn read(state: &State) -> Result<String> {
    platform::clipboard::read(&state.platform).await
}

/// Write to the clipboard, then emit a debounced `clipboard:changed` event
/// on the calling window. The debounce uses `state.last_clipboard` so
/// repeated identical writes (which can happen when a user pastes the same
/// value) don't fan out as event noise.
pub(super) async fn write(state: &State, text: &str, window: &Window<'_>) -> Result<()> {
    if text.len() > MAX_CLIPBOARD_BYTES {
        return Err(Error::InvalidArgument(format!(
            "text exceeds {MAX_CLIPBOARD_BYTES} bytes"
        )));
    }

    platform::clipboard::write(&state.platform, text).await?;

    let mut last = state.last_clipboard.lock().await;
    if last.as_deref() != Some(text) {
        *last = Some(text.to_owned());
        // The event payload type is defined alongside the `Events` impl in
        // `src/extensions/events/mod.rs`, so the engine codegen can mirror
        // it to TS in one place.
        window.emit(
            "clipboard:changed",
            &super::super::events::ClipboardChanged {
                contents: text.to_owned(),
                timestamp_ms: now_ms(),
            },
        )?;
    }

    Ok(())
}

fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

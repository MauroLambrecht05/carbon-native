//! Clipboard subsystem. Delegates to the per-OS backend chosen in `mod.rs`.

use super::PlatformHandle;
use crate::Result;

pub async fn read(handle: &PlatformHandle) -> Result<String> {
    handle.backend.read_clipboard().await
}

pub async fn write(handle: &PlatformHandle, text: &str) -> Result<()> {
    handle.backend.write_clipboard(text).await
}

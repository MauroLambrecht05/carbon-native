//! macOS backend.
//!
//! Real impl calls AppKit (`NSPasteboard`) via `objc2`. Pasteboard calls
//! are main-thread-only, so initialization grabs a sender to a main-queue
//! dispatcher and routes work through that.

use nova::ext::SetupContext;

use crate::{Error, Result};

#[derive(Clone)]
pub struct Backend;

impl Backend {
    pub async fn initialize(_ctx: &SetupContext<'_>) -> Result<Self> {
        Ok(Self)
    }

    pub async fn read_clipboard(&self) -> Result<String> {
        Err(Error::NotAvailable("macos backend not yet implemented".into()))
    }

    pub async fn write_clipboard(&self, _text: &str) -> Result<()> {
        Err(Error::NotAvailable("macos backend not yet implemented".into()))
    }

    pub async fn read_packaged_asset(&self, _path: &str) -> Result<Vec<u8>> {
        Err(Error::NotAvailable("packaged assets not yet implemented".into()))
    }
}

//! Linux backend.
//!
//! Real impl talks to X11/Wayland clipboards (e.g. `arboard`) on a dedicated
//! blocking thread. The async surface here exists so the rest of the plugin
//! doesn't need to know about that.

use nova::ext::SetupContext;

use crate::{Error, Result};

#[derive(Clone)]
pub struct Backend;

impl Backend {
    pub async fn initialize(_ctx: &SetupContext<'_>) -> Result<Self> {
        Ok(Self)
    }

    pub async fn read_clipboard(&self) -> Result<String> {
        Err(Error::NotAvailable("linux backend not yet implemented".into()))
    }

    pub async fn write_clipboard(&self, _text: &str) -> Result<()> {
        Err(Error::NotAvailable("linux backend not yet implemented".into()))
    }

    pub async fn read_packaged_asset(&self, _path: &str) -> Result<Vec<u8>> {
        Err(Error::NotAvailable("packaged assets not yet implemented".into()))
    }
}

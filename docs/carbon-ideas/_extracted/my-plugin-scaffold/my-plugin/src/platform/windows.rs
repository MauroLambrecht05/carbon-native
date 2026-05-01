//! Windows backend.
//!
//! Real impl uses the `windows` crate's clipboard APIs. They require a
//! window handle and are STA-bound; initialization grabs the engine's
//! main-thread executor.

use nova::ext::SetupContext;

use crate::{Error, Result};

#[derive(Clone)]
pub struct Backend;

impl Backend {
    pub async fn initialize(_ctx: &SetupContext<'_>) -> Result<Self> {
        Ok(Self)
    }

    pub async fn read_clipboard(&self) -> Result<String> {
        Err(Error::NotAvailable("windows backend not yet implemented".into()))
    }

    pub async fn write_clipboard(&self, _text: &str) -> Result<()> {
        Err(Error::NotAvailable("windows backend not yet implemented".into()))
    }

    pub async fn read_packaged_asset(&self, _path: &str) -> Result<Vec<u8>> {
        Err(Error::NotAvailable("packaged assets not yet implemented".into()))
    }
}

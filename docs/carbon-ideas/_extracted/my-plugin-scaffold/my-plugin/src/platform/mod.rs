//! Cross-cutting OS-specific code.
//!
//! Used by extension impls — `commands` for clipboard work, `protocols`
//! for asset reads, etc. All branching on `target_os` is concentrated here
//! so adding a new OS is a matter of adding one file under this module.
//!
//! ## Layout
//!
//! Each subsystem (clipboard, assets, …) is a submodule of this file that
//! delegates to the per-OS `Backend` selected by cfg-gates below.

use nova::ext::SetupContext;

use crate::Result;

#[cfg(target_os = "linux")]   mod linux;
#[cfg(target_os = "macos")]   mod macos;
#[cfg(target_os = "windows")] mod windows;

#[cfg(target_os = "linux")]   use linux   as backend;
#[cfg(target_os = "macos")]   use macos   as backend;
#[cfg(target_os = "windows")] use windows as backend;

pub mod clipboard;

/// Opaque handle to platform-specific resources held for the life of the
/// plugin. Constructed once from `Plugin::create`.
#[derive(Clone)]
pub struct PlatformHandle {
    pub(crate) backend: backend::Backend,
}

impl PlatformHandle {
    pub async fn initialize(ctx: &SetupContext<'_>) -> Result<Self> {
        Ok(Self {
            backend: backend::Backend::initialize(ctx).await?,
        })
    }

    /// Read a file packaged into the host binary at build time.
    /// Used by the `Protocols` extension's asset handler.
    pub async fn read_packaged_asset(&self, path: &str) -> Result<Vec<u8>> {
        self.backend.read_packaged_asset(path).await
    }
}

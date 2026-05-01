//! Extension point: **`nova::ext::Protocols`**.
//!
//! Registers custom URL schemes the engine routes to this plugin. Useful
//! for:
//!   * deep-linking (`my-plugin://open?path=...`),
//!   * loading bundled assets in renderer code (`my-plugin-asset://icon.png`),
//!   * OAuth callback URIs.
//!
//! Each declared scheme gets a per-request handler that runs on the engine
//! runtime and produces a typed response. The engine handles transport,
//! caching, and security headers.
//!
//! ## Scheme rules
//!
//! * Names must be lowercase, kebab-case, prefixed with the plugin id —
//!   `nova plugin verify` enforces this.
//! * Schemes are reserved across the whole host app; the engine refuses
//!   to load two plugins that claim the same one.

use nova::ext::Protocols;
use nova::ext::protocol::{ProtocolRequest, ProtocolResponse};

use crate::plugin::Plugin;
use crate::Result;

#[nova::extension]
impl Protocols for Plugin {
    /// Handles `my-plugin-asset://<path>` requests from the renderer. Used
    /// by widgets that reference packaged images.
    #[nova::protocol(scheme = "my-plugin-asset")]
    async fn handle_asset(&self, req: ProtocolRequest) -> Result<ProtocolResponse> {
        let path = req.url().path().trim_start_matches('/');
        let bytes = self.state().platform.read_packaged_asset(path).await?;
        Ok(ProtocolResponse::ok(bytes).content_type_from_path(path))
    }
}

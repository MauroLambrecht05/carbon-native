//! Typed view of the `[config]` block in plugin.toml.
//!
//! The host has already validated values against `[config.schema]`
//! before reaching us, so this is the *plugin's* shape, not a
//! re-validation. Field defaults below mirror the `default = ...`
//! entries in the manifest; if they ever drift, `carbon plugin check`
//! flags it.

use carbon_plugin::Context;
use serde::Deserialize;

use crate::Result;

/// Validated configuration for {{plugin_name}}.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Word used by the `echo` command. Mirrors `[config.schema.greeting]`.
    #[serde(default = "default_greeting")]
    pub greeting: String,
}

fn default_greeting() -> String {
    "hello".into()
}

impl Config {
    /// Pull `[config]` values out of the host context.
    ///
    /// Errors if a *post-validation* mismatch is detected — that
    /// shouldn't happen in production but can during dev when the host
    /// and plugin disagree on schema (e.g. you bumped the manifest but
    /// haven't rebuilt the .dll yet).
    pub fn from_context(cx: &Context) -> Result<Self> {
        Ok(cx.config::<Self>()?)
    }
}

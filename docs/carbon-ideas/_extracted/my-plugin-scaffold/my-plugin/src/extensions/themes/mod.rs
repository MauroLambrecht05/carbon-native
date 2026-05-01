//! Extension point: **`nova::ext::Themes`**.
//!
//! Contributes named themes the host app's theme picker can pick up. A
//! theme is a JSON file under `assets/themes/` with a structured palette;
//! the engine merges every plugin's themes into a single registry at
//! host-build time.
//!
//! ## When to use this
//!
//! Plugins that only use *colors* and *typography* belong here. Plugins
//! that need to draw something custom belong in the `widgets` extension.
//!
//! ## File format
//!
//! Theme JSON shape is owned by the engine — see `nova::ext::theme::Theme`.
//! Color values are `#rrggbb` strings, font sizes are integers (logical px),
//! semantic slots match the engine's design-token list.

use nova::ext::Themes;

use crate::plugin::Plugin;

#[nova::extension]
impl Themes for Plugin {
    /// One `#[nova::theme(...)]` line per shipped theme. The `path` is
    /// relative to `assets.themes` declared in
    /// `[package.metadata.nova.assets]`.
    #[nova::theme(name = "Solarized Dark", path = "solarized-dark.json")]
    fn declare_solarized_dark() {}

    #[nova::theme(name = "Solarized Light", path = "solarized-light.json")]
    fn declare_solarized_light() {}
}

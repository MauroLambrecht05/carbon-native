//! Extension point: **`nova::ext::Widgets`**.
//!
//! Custom Skia-rendered components contributed to the renderer. Each
//! `#[nova::widget(...)]`-tagged item below registers a JSX intrinsic in
//! the host's TS, namespaced by plugin id:
//!
//! ```tsx
//! <my-plugin:gauge value={0.6} accent="#3b82f6" />
//! ```
//!
//! Gated behind the `widgets` Cargo feature so plugins that don't need
//! Skia can drop the dependency entirely. See `Cargo.toml`.
//!
//! ## Lifecycle
//!
//! 1. **Mount** — `Widget::create` runs once when the JSX node is committed
//!    to the tree. Pure data construction; no I/O.
//! 2. **Layout** — engine calls `layout(constraints)`. Return a `Size`. Pure.
//! 3. **Paint** — engine calls `paint(canvas, ctx)`. Synchronous, must not
//!    block. Anything heavy (image decode, network) must be done off this
//!    path and cached.
//! 4. **Update** — when props change, the engine constructs a new instance
//!    and the renderer interpolates between the old and new during the
//!    next frame.

use nova::ext::Widgets;

use crate::plugin::Plugin;

mod gauge;

#[nova::extension]
impl Widgets for Plugin {
    /// One `#[nova::widget(...)]` line per widget. The macro:
    ///   - registers the widget's tag name under this plugin's namespace,
    ///   - hooks it into the renderer's element registry,
    ///   - emits a JSX type augmentation into the host's TS surface so
    ///     `<my-plugin:gauge ... />` is type-checked.
    #[nova::widget(tag = "gauge", impl_ = "gauge::GaugeWidget")]
    fn declare_gauge() {}
}

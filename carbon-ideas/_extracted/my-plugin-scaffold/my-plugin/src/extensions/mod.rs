//! Extension point implementations.
//!
//! One submodule per extension point this plugin fills. Each submodule's
//! `mod.rs` contains exactly one `#[nova::extension] impl <Trait> for Plugin`
//! block. The macro registers the impl with the engine.
//!
//! ## Adding an extension
//!
//! 1. Pick the trait from `nova::ext::*` you want to implement.
//! 2. `mkdir src/extensions/<your-extension>` and create `mod.rs` with the
//!    impl block.
//! 3. Add `pub mod <your-extension>;` below.
//! 4. Cargo build — the engine discovers the new impl via the inventory.
//!
//! No registration call, no manifest update, no host-side change required.
//!
//! ## Adding a NEW extension *point*
//!
//! Out of scope for plugin authors — that's an engine change. But if you're
//! patching the engine: add a new trait to `nova::ext`, add codegen for any
//! TS-side surface it exposes, and document it in the host's `nova plugin
//! scaffold` template. Existing plugins don't need to change.

pub mod commands;
pub mod events;
pub mod lifecycle;
pub mod menus;
pub mod protocols;
pub mod themes;

#[cfg(feature = "widgets")]
pub mod widgets;

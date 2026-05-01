//! Manual ABI glue.
//!
//! Almost everything an author writes goes through the `#[entry]`,
//! `#[command]`, and `event!` macros — they expand into the right
//! `extern "C"` shape and the right v-table fill. This module exists
//! for the rare case where you need to opt out of the macros and
//! emit FFI symbols by hand: a custom calling convention, a function
//! pointer that has to outlive the plugin, or a fallback for languages
//! that compile through Rust (a future Nim binding).
//!
//! It is intentionally empty in the template. The header below
//! references the documents you need before touching FFI directly.
//!
//! Read first:
//! - `../../../../docs/01-plugin-abi.md` — v-table, panic safety, struct_size.
//! - `../../../../docs/07-versioning.md`  — when to bump abi_version.

#![allow(dead_code)]

// If you ever need to emit a raw symbol, do it here so it's grep-able:
//
// #[no_mangle]
// pub extern "C" fn my_custom_symbol(...) -> ... { ... }
//
// Don't sprinkle `#[no_mangle]` across the crate — symbol leakage in
// .dll's is hard to diagnose.

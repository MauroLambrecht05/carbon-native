//! Manual ABI glue. Empty by default.
//!
//! The Zig SDK's `cx.register(name, fn)` and `cx.emit(...)` already
//! emit the right callconv(.C) shape and the right v-table fill. This
//! module exists for the rare case where you need to opt out — a
//! custom calling convention, a function pointer that has to outlive
//! the plugin, or an alternate symbol the host looks up directly.
//!
//! Read first:
//!   - ../../../../docs/01-plugin-abi.md (v-table, panic safety, struct_size)
//!   - ../../../../docs/07-versioning.md (when to bump abi_version)
//!
//! If you do export a raw symbol, do it here so it's grep-able:
//!
//!   export fn my_symbol(...) callconv(.C) ... { ... }

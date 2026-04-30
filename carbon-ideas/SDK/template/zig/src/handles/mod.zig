//! Resource handles surfaced from this plugin to the TS layer.
//!
//! See ../../../../docs/05-resource-handles.md for the wire shape and
//! lifecycle. The template ships none by default — `Handle(T)` lives
//! in the carbon module; instantiate it with your own struct.
//!
//! When you add one:
//!
//!   1. Define the type with a `deinit(self: *T) void` for
//!      synchronous teardown.
//!   2. Choose a stable wire tag string (e.g. "FileWatcher").
//!   3. Return `carbon.Handle(T).init(cx, ptr, "FileWatcher")` from a
//!      command. The host hands the TS layer an opaque ID; the bytes
//!      never round-trip.
//!   4. Bump `[handles].max_live` if your live count is unusual.

// pub const FileWatcher = @import("file_watcher.zig").FileWatcher;

//! Module root — re-exports the public surface used by `main.zig`,
//! tests, and benchmarks. Keeping this thin means any consumer (real
//! load, test harness, bench) sees the same module graph.
//!
//! Layout:
//!   - root.zig        — this file; module graph entry.
//!   - main.zig        — exported C-ABI entry point (carbon_plugin_entry).
//!   - state.zig       — plugin-wide state + Persist for hot reload.
//!   - config.zig      — typed view of [config.schema].
//!   - errors.zig      — error set + Reply mapping.
//!   - events.zig      — typed wrappers around Context.emit.
//!   - permissions.zig — capability negotiation.
//!   - commands/       — one file per command handler.
//!   - handles/        — long-lived resources surfaced via Handle(T).
//!   - abi/            — opt-out FFI glue (empty by default).

pub const State = @import("state.zig").State;
pub const state = @import("state.zig");
pub const Config = @import("config.zig").Config;
pub const Error = @import("errors.zig").Error;
pub const errors = @import("errors.zig");
pub const events = @import("events.zig");
pub const permissions = @import("permissions.zig");
pub const commands = @import("commands/mod.zig");
pub const handles = @import("handles/mod.zig");

//! Command registry. One file per command, all wired here.
//!
//! Names *must* match the keys in `[commands]` in plugin.toml —
//! `carbon plugin check` enforces this at the CLI before the host
//! ever loads the .dll.

const carbon = @import("carbon");

pub const ping = @import("ping.zig").ping;
pub const echo = @import("echo.zig").echo;

pub fn register(cx: *carbon.Context) !void {
    try cx.register("ping", ping);
    try cx.register("echo", echo);
}

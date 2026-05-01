//! Typed view of the [config] block in plugin.toml. The host has
//! already validated values against [config.schema] before reaching us;
//! we just shape it for the plugin's use.
//!
//! Fields are owned by the Config struct and freed in `deinit`. Don't
//! hold pointers to Config fields beyond the State that owns the
//! Config — hot reload and unload both call `deinit` on the way out.

const std = @import("std");
const carbon = @import("carbon");

pub const Config = struct {
    /// Word used by the `echo` command. Heap-allocated because the
    /// host hands us a borrowed slice; we copy so State outlives the
    /// host's value table.
    greeting: []u8,

    pub fn fromContext(cx: *carbon.Context) !Config {
        const greeting = try cx.configStringOwned(cx.allocator, "greeting", "hello");
        return .{ .greeting = greeting };
    }

    pub fn deinit(self: *Config, allocator: std.mem.Allocator) void {
        allocator.free(self.greeting);
    }
};

//! Typed wrappers around Context.emit.
//!
//! Zig has no proc macros so we emit the bookkeeping (registering the
//! event name with the host so it can validate emits against
//! [events] in plugin.toml) by convention: every public function in
//! this file corresponds to a row in [events]. `carbon plugin check`
//! diffs the two.

const carbon = @import("carbon");
const build_info = @import("build_info");

/// Payload of the `ready` event. Kept as a struct so adding fields is
/// non-breaking on the wire (consumers ignore unknown MessagePack
/// keys).
pub const Ready = struct {
    plugin: []const u8,
    version: []const u8,
};

/// Fired once after `init()` succeeds. Listened to from TS via
/// `listen("{{plugin_name}}::ready", ...)`. Replays = "last" in the
/// manifest, so late subscribers still see it exactly once.
pub fn ready(cx: *carbon.Context) !void {
    try cx.emit("ready", Ready{
        .plugin = build_info.name,
        .version = build_info.version,
    });
}

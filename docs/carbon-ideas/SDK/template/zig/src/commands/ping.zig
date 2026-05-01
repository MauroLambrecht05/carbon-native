//! `ping` — health check.
//!
//! The simplest possible command. Used by `carbon dev` after every
//! reload to confirm the plugin came up clean; copy-paste it as a
//! starting point for new commands.

const carbon = @import("carbon");
const State = @import("../state.zig").State;

const Pong = struct {
    message: []const u8,
    calls: u64,
};

pub fn ping(call: *carbon.Call) callconv(.C) carbon.Reply {
    const state = call.state(State);
    const calls = state.tick();
    return carbon.Reply.okJson(Pong{ .message = "pong", .calls = calls });
}

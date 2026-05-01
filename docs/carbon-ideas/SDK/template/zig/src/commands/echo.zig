//! `echo` — example with arg parsing, error path, and state access.
//!
//! Demonstrates:
//!   - typed Args parsed by the SDK's comptime field-walker
//!   - structured failure via `errors.toReply` (BadArgs maps to
//!     wire kind "bad_args")
//!   - reading config off State without copying

const std = @import("std");
const carbon = @import("carbon");
const State = @import("../state.zig").State;
const errors = @import("../errors.zig");

const Args = struct {
    message: []const u8,
};

const Reply = struct {
    greeting: []const u8,
    message: []const u8,
    length: u64,
};

pub fn echo(call: *carbon.Call) callconv(.C) carbon.Reply {
    const args = call.args(Args) catch return errors.toReply(errors.Error.BadArgs);

    if (args.message.len == 0) {
        return errors.toReply(errors.Error.BadArgs);
    }

    const state = call.state(State);
    _ = state.tick();

    // length is char count, not byte count, so callers measuring user-
    // visible string length get the same answer Rust's chars().count()
    // would give. We accept the O(n) cost; messages are short.
    const utf8_len = std.unicode.utf8CountCodepoints(args.message) catch args.message.len;

    return carbon.Reply.okJson(Reply{
        .greeting = state.config.greeting,
        .message = args.message,
        .length = utf8_len,
    });
}

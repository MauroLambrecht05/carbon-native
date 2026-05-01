// =============================================================================
// platform/linux.zig — linux backend.
// =============================================================================
const std  = @import("std");
const nova = @import("nova");

pub const Backend = struct {
    pub fn initialize(_: *nova.ext.SetupContext) !Backend {
        return .{};
    }

    pub fn readClipboard(_: *Backend, _: std.mem.Allocator) nova.Task([]u8) {
        return nova.Task([]u8).fail(nova.Error.not_available("linux clipboard not yet implemented"));
    }

    pub fn writeClipboard(_: *Backend, _: []const u8) !void {
        return nova.Error.not_available("linux clipboard not yet implemented");
    }

    pub fn readPackagedAsset(_: *Backend, _: []const u8) nova.Task([]u8) {
        return nova.Task([]u8).fail(nova.Error.not_available("packaged assets not yet implemented"));
    }
};

// =============================================================================
// platform/platform.zig — cross-cutting OS abstraction.
//
// Per-OS files (linux.zig / macos.zig / windows.zig) provide a `Backend`
// struct conforming to the same shape; this file picks one at comptime and
// re-exports the subsystem facades.
// =============================================================================
const std     = @import("std");
const builtin = @import("builtin");
const nova    = @import("nova");

const backend_mod = switch (builtin.os.tag) {
    .linux   => @import("linux.zig"),
    .macos   => @import("macos.zig"),
    .windows => @import("windows.zig"),
    else     => @compileError("unsupported platform"),
};

pub const PlatformHandle = struct {
    backend: backend_mod.Backend,

    pub fn initialize(ctx: *nova.ext.SetupContext) !PlatformHandle {
        return .{ .backend = try backend_mod.Backend.initialize(ctx) };
    }

    pub fn readPackagedAsset(self: *PlatformHandle, path: []const u8) nova.Task([]u8) {
        return self.backend.readPackagedAsset(path);
    }
};

pub const clipboard = struct {
    pub fn read(allocator: std.mem.Allocator, h: *PlatformHandle) nova.Task([]u8) {
        return h.backend.readClipboard(allocator);
    }
    pub fn write(h: *PlatformHandle, text: []const u8) !void {
        return h.backend.writeClipboard(text);
    }
};

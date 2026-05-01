// =============================================================================
// plugin.zig — Plugin struct (state container).
//
// Extension structs in src/extensions/<name>/ receive a `*Plugin` and act on
// its `State`. The Plugin itself owns no behaviour beyond construction and
// shutdown.
// =============================================================================
const std  = @import("std");
const nova = @import("nova");

const PlatformHandle = @import("platform/platform.zig").PlatformHandle;

pub const State = struct {
    allocator:        std.mem.Allocator,
    platform:         PlatformHandle,

    last_clipboard:   ?[]u8 = null,
    last_clipboard_mu: std.Thread.Mutex = .{},

    pub fn deinit(self: *State) void {
        if (self.last_clipboard) |buf| self.allocator.free(buf);
    }
};

pub const Plugin = struct {
    state: State,

    /// Engine-invoked constructor. Runs on the engine runtime, after the
    /// runtime is up but before any extension method is called.
    pub fn create(ctx: *nova.ext.SetupContext) !*Plugin {
        const allocator = ctx.allocator;
        const self      = try allocator.create(Plugin);
        self.* = .{
            .state = .{
                .allocator = allocator,
                .platform  = try PlatformHandle.initialize(ctx),
            },
        };
        return self;
    }

    pub fn destroy(self: *Plugin, allocator: std.mem.Allocator) void {
        self.state.deinit();
        allocator.destroy(self);
    }
};

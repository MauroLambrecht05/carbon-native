//! Plugin-wide state. Allocated on init, freed by the host on unload
//! (after `onUnload` runs). `State` is shared across the runtime's
//! worker threads, so any mutable field needs a synchronisation
//! primitive — Zig doesn't enforce Send/Sync at compile time, so we're
//! deliberate about where atomics vs locks live.

const std = @import("std");
const carbon = @import("carbon");
const Config = @import("config.zig").Config;

pub const State = struct {
    allocator: std.mem.Allocator,
    config: Config,

    /// Per-process call counter. Atomic because every command touches
    /// it on hot path; using a Mutex here would serialize commands
    /// pointlessly.
    calls: std.atomic.Value(u64),

    pub fn create(allocator: std.mem.Allocator, config: Config) !*State {
        const self = try allocator.create(State);
        errdefer allocator.destroy(self);
        self.* = .{
            .allocator = allocator,
            .config = config,
            .calls = std.atomic.Value(u64).init(0),
        };
        return self;
    }

    pub fn restore(allocator: std.mem.Allocator, config: Config, snap: Snapshot) !*State {
        const self = try create(allocator, config);
        self.calls.store(snap.calls, .monotonic);
        return self;
    }

    pub fn destroy(self: *State) void {
        self.config.deinit(self.allocator);
        self.allocator.destroy(self);
    }

    pub fn tick(self: *State) u64 {
        return self.calls.fetchAdd(1, .monotonic) + 1;
    }

    pub fn count(self: *State) u64 {
        return self.calls.load(.monotonic);
    }

    /// Snapshot the bits we want to survive a hot reload. Anything not
    /// in here is rebuilt on the new instance; that's usually the
    /// right default — keep snapshots small.
    pub fn snapshot(self: *State) Snapshot {
        return .{
            .schema = SCHEMA,
            .calls = self.calls.load(.monotonic),
        };
    }
};

pub const SCHEMA: u32 = 1;

/// Bytes-shaped view of `State`. Versioned so we can reject old
/// snapshots cleanly when the field set changes.
pub const Snapshot = struct {
    schema: u32,
    calls: u64,

    pub fn validate(self: Snapshot) !void {
        if (self.schema != SCHEMA) return error.SnapshotSchemaMismatch;
    }
};

// ─── Lifecycle hooks ──────────────────────────────────────────────────
// These are wired in main.zig via `cx.onSuspend(...)` etc. The defaults
// log at debug level — override what you need.

pub fn onSuspend(cx: *carbon.Context) void {
    _ = cx;
    std.log.debug("{{plugin_name}}: suspend", .{});
}

pub fn onResume(cx: *carbon.Context) void {
    _ = cx;
    std.log.debug("{{plugin_name}}: resume", .{});
}

pub fn onUnload(cx: *carbon.Context) void {
    if (cx.tryState(State)) |s| {
        std.log.info(
            "{{plugin_name}}: unloading; calls={d}",
            .{s.count()},
        );
    }
}

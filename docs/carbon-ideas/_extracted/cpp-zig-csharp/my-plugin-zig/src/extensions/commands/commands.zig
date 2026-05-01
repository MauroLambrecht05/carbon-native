// =============================================================================
// extensions/commands/commands.zig — Commands extension impl.
//
// The engine validates this struct against `nova.ext.Commands` at comptime:
// each `pub fn` annotated with the marker pattern below must be `async`,
// take a `*Plugin` as the first argument, and return `nova.Task(T)` where
// T is `Serialize`.
//
// Permission strings live in the `permissions` const next to the function
// — the engine pairs them up via comptime reflection.
// =============================================================================
const std  = @import("std");
const nova = @import("nova");

const Plugin = @import("../../plugin.zig").Plugin;
const events = @import("../events/events.zig");

const platform = @import("../../platform/platform.zig");

const MAX_CLIPBOARD_BYTES: usize = 8 * 1024 * 1024;

/// Per-command permission map. Keys are method names; values are the
/// permission identifier required to invoke them.  An entry of `null`
/// (or absence) means no permission required.
pub const permissions = .{
    .read_clipboard  = "allow-read-clipboard",
    .write_clipboard = "allow-write-clipboard",
    .ping            = null,
};

// ─── read_clipboard ──────────────────────────────────────────────────────────
pub fn read_clipboard(plugin: *Plugin) nova.Task([]u8) {
    return platform.clipboard.read(plugin.state.allocator, &plugin.state.platform);
}

// ─── write_clipboard ─────────────────────────────────────────────────────────
pub fn write_clipboard(
    plugin: *Plugin,
    text:   []const u8,
    window: *nova.ext.Window,
) nova.Task(void) {
    if (text.len > MAX_CLIPBOARD_BYTES) {
        return nova.Task(void).fail(nova.Error.invalid_argument(
            "text exceeds max clipboard bytes",
        ));
    }
    return clipboardWriteAndEmit(plugin, text, window);
}

fn clipboardWriteAndEmit(
    plugin: *Plugin,
    text:   []const u8,
    window: *nova.ext.Window,
) nova.Task(void) {
    return nova.spawn(struct {
        fn run(p: *Plugin, t: []const u8, w: *nova.ext.Window) !void {
            try platform.clipboard.write(&p.state.platform, t);

            // Debounced emit — last_clipboard tracks the most recent value.
            p.state.last_clipboard_mu.lock();
            defer p.state.last_clipboard_mu.unlock();

            if (p.state.last_clipboard) |prev| {
                if (std.mem.eql(u8, prev, t)) return;
                p.state.allocator.free(prev);
            }
            p.state.last_clipboard = try p.state.allocator.dupe(u8, t);

            try w.emit("clipboard:changed", events.ClipboardChanged{
                .contents     = t,
                .timestamp_ms = @intCast(std.time.milliTimestamp()),
            });
        }
    }.run, .{ plugin, text, window });
}

// ─── ping ────────────────────────────────────────────────────────────────────
pub fn ping(_: *Plugin, message: []const u8) nova.Task([]const u8) {
    return nova.Task([]const u8).ready(message);
}

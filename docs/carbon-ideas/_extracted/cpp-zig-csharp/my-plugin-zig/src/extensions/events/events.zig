// =============================================================================
// extensions/events/events.zig — Events extension impl.
//
// Event payload structs and the `events` decl that lists them. The engine
// reads `events` at comptime to populate the host's TS surface and to
// validate `Window.emit` calls statically.
// =============================================================================
const nova = @import("nova");

// ─── payload types ───────────────────────────────────────────────────────────

pub const ClipboardChanged = struct {
    contents:      []const u8,
    timestamp_ms:  u64,

    // Field-rename map for the wire. The engine's serializer reads this
    // table to translate field names to camelCase JSON.
    pub const json_field_names = .{
        .contents     = "contents",
        .timestamp_ms = "timestampMs",
    };
};

// ─── declared events ─────────────────────────────────────────────────────────
//
// Comptime list. Each entry pairs a name with its payload type. The engine
// uses this to build a typed event registry at startup.

pub const events = .{
    .{ .name = "clipboard:changed", .payload = ClipboardChanged },
};

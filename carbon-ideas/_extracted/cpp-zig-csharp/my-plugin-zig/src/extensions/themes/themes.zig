// =============================================================================
// extensions/themes/themes.zig — Themes extension impl.
//
// Each entry references a JSON file under assets/themes/. The engine merges
// every plugin's themes into a single registry at host-build time.
// =============================================================================

pub const themes = .{
    .{ .name = "Solarized Dark",  .path = "solarized-dark.json"  },
    .{ .name = "Solarized Light", .path = "solarized-light.json" },
};

//! Capability negotiation helpers.
//!
//! `main.zig::init` calls `checkRequired` after the v-table is set up
//! but before any state is built — refusing to load with
//! `error.PermissionDenied` short-circuits cleanly through `errdefer`.
//!
//! Edit `required` and `optional` below as you grow the plugin.

const carbon = @import("carbon");

/// Required capabilities for {{plugin_name}}. The host refuses to load
/// the plugin if any of these wasn't granted.
pub const required = &[_]carbon.CapabilityKind{};

/// Optional capabilities. Absent ones produce a `null` token at
/// runtime; commands that need them must degrade gracefully. Surface
/// the absence to the user via a `<plugin>::permission_required`
/// event when appropriate.
pub const optional = &[_]carbon.CapabilityKind{};

pub fn checkRequired(cx: *carbon.Context) !void {
    inline for (required) |kind| {
        if (!cx.capabilities().has(kind)) return error.PermissionDenied;
    }
}

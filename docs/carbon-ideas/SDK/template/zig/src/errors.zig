//! Plugin error set + helpers to turn errors into Reply values.
//!
//! Zig's error sets are open — concrete sites may add to this set and
//! callers will still type-check. `toReply` is the *single* place we
//! map the open set to the closed wire `kind` strings, so an unmapped
//! error becomes "internal" rather than failing to compile somewhere.

const carbon = @import("carbon");

pub const Error = error{
    BadArgs,
    BadHandle,
    Cancelled,
    ConfigInvalid,
    HostFailed,
    NotFound,
    OutOfMemory,
    PermissionDenied,
    SnapshotSchemaMismatch,

    // Add your own as needed; toReply has a default branch.
};

/// Map an error to the reserved kind strings used in
/// docs/03-ipc-protocol.md §3. Unknown errors collapse to "internal".
pub fn kindOf(err: anyerror) []const u8 {
    return switch (err) {
        Error.BadArgs                  => "bad_args",
        Error.BadHandle                => "bad_handle",
        Error.Cancelled                => "cancelled",
        Error.ConfigInvalid            => "config",
        Error.NotFound                 => "not_found",
        Error.OutOfMemory              => "internal",
        Error.PermissionDenied         => "permission_denied",
        Error.HostFailed               => "internal",
        Error.SnapshotSchemaMismatch   => "internal",
        else                           => "internal",
    };
}

/// Convert an error to the structured Reply shape the host expects.
/// The message is stable enough to surface in devtools but light on
/// detail — caller-facing detail belongs in the structured `data`
/// field, which `Reply.errWithData` provides.
pub fn toReply(err: anyerror) carbon.Reply {
    const kind = kindOf(err);
    return switch (err) {
        Error.BadArgs           => carbon.Reply.err(kind, "invalid arguments"),
        Error.BadHandle         => carbon.Reply.err(kind, "invalid handle"),
        Error.Cancelled         => carbon.Reply.err(kind, "cancelled"),
        Error.ConfigInvalid     => carbon.Reply.err(kind, "config invalid"),
        Error.NotFound          => carbon.Reply.err(kind, "not found"),
        Error.OutOfMemory       => carbon.Reply.err(kind, "out of memory"),
        Error.PermissionDenied  => carbon.Reply.err(kind, "permission denied"),
        Error.HostFailed        => carbon.Reply.err(kind, "host call failed"),
        Error.SnapshotSchemaMismatch => carbon.Reply.err(kind, "snapshot schema mismatch"),
        else                    => carbon.Reply.err(kind, "internal"),
    };
}

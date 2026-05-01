// =============================================================================
// Extensions/Events/ClipboardChanged.cs — wire-format event payload.
//
// Anything that crosses the IPC boundary lives next to the Events impl so
// the codegen finds it by walking one folder.
// =============================================================================
using System.Text.Json.Serialization;

namespace MyPlugin.Extensions.Events;

public sealed class ClipboardChanged
{
    [JsonPropertyName("contents")]
    public required string Contents { get; init; }

    [JsonPropertyName("timestampMs")]
    public required ulong TimestampMs { get; init; }
}

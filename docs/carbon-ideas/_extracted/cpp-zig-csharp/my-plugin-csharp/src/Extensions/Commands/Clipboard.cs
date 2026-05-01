// =============================================================================
// Extensions/Commands/Clipboard.cs — handler bodies.
//
// `Commands.cs` keeps the [NovaExtension] class readable as a dispatch table
// by delegating real work here. Group commands by topic (one static class
// per cluster) once you have more than a handful.
// =============================================================================
using System;
using System.Threading.Tasks;

using Nova;
using Nova.Ext;

using MyPlugin.Extensions.Events;
using MyPlugin.Platform;

namespace MyPlugin.Extensions.Commands;

internal static class Clipboard
{
    private const int MaxBytes = 8 * 1024 * 1024;

    public static Task<string> ReadAsync(State state)
        => PlatformClipboard.ReadAsync(state.Platform);

    public static async Task WriteAsync(State state, string text, Window window)
    {
        if (text.Length > MaxBytes)
            throw NovaError.InvalidArgument($"text exceeds {MaxBytes} bytes");

        await PlatformClipboard.WriteAsync(state.Platform, text);

        if (state.UpdateLastClipboard(text))
        {
            await window.EmitAsync("clipboard:changed",
                new ClipboardChanged
                {
                    Contents    = text,
                    TimestampMs = (ulong)DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(),
                });
        }
    }
}

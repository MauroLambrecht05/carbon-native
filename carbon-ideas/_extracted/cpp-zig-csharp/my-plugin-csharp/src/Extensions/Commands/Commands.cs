// =============================================================================
// Extensions/Commands/Commands.cs — Commands extension impl.
//
// Each [NovaCommand] method below is exposed to the host's TS as
// `nova.plugins.<id>.<methodName-camelCased>`. The source generator:
//
//   1. Records each (method, permission) pair in the registration table
//      it emits into the assembly.
//   2. Generates the IPC dispatch shim (arg deserialization + permission
//      check + invocation).
//   3. Annotates the method's signature in metadata so `nova plugin scan`
//      can mirror it to TS without re-reading source.
// =============================================================================
using System.Threading.Tasks;

using Nova;
using Nova.Ext;

namespace MyPlugin.Extensions.Commands;

[NovaExtension(typeof(Plugin))]
public sealed class Commands : ICommands
{
    private readonly Plugin _plugin;

    public Commands(Plugin plugin) => _plugin = plugin;

    // ── readClipboard ─────────────────────────────────────────────────────
    [NovaCommand("readClipboard", Permission = "allow-read-clipboard")]
    public Task<string> ReadClipboardAsync()
        => Clipboard.ReadAsync(_plugin.State);

    // ── writeClipboard ────────────────────────────────────────────────────
    [NovaCommand("writeClipboard", Permission = "allow-write-clipboard")]
    public Task WriteClipboardAsync(string text, Window window)
        => Clipboard.WriteAsync(_plugin.State, text, window);

    // ── ping ──────────────────────────────────────────────────────────────
    // Sync, no permission. Smoke test for the IPC plumbing.
    [NovaCommand("ping")]
    public string Ping(string message) => message;
}

// =============================================================================
// Platform/LinuxBackend.cs — linux backend stub.
// =============================================================================
using System.Threading.Tasks;

using Nova.Ext;

namespace MyPlugin.Platform;

internal sealed class LinuxBackend : IPlatformBackend
{
    public static Task<LinuxBackend> InitializeAsync(SetupContext _)
        => Task.FromResult(new LinuxBackend());

    public Task<string> ReadClipboardAsync()
        => throw NovaError.NotAvailable("linux clipboard not yet implemented");

    public Task WriteClipboardAsync(string _)
        => throw NovaError.NotAvailable("linux clipboard not yet implemented");

    public Task<byte[]> ReadPackagedAssetAsync(string _)
        => throw NovaError.NotAvailable("packaged assets not yet implemented");
}

// Placeholders — concrete impls live in Mac/Windows files.
internal sealed class MacBackend     : IPlatformBackend
{
    public static Task<MacBackend> InitializeAsync(SetupContext _) => Task.FromResult(new MacBackend());
    public Task<string> ReadClipboardAsync() => throw NovaError.NotAvailable("macos backend stub");
    public Task         WriteClipboardAsync(string _) => throw NovaError.NotAvailable("macos backend stub");
    public Task<byte[]> ReadPackagedAssetAsync(string _) => throw NovaError.NotAvailable("packaged assets stub");
}

internal sealed class WindowsBackend : IPlatformBackend
{
    public static Task<WindowsBackend> InitializeAsync(SetupContext _) => Task.FromResult(new WindowsBackend());
    public Task<string> ReadClipboardAsync() => throw NovaError.NotAvailable("windows backend stub");
    public Task         WriteClipboardAsync(string _) => throw NovaError.NotAvailable("windows backend stub");
    public Task<byte[]> ReadPackagedAssetAsync(string _) => throw NovaError.NotAvailable("packaged assets stub");
}

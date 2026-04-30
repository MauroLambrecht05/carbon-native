// =============================================================================
// Platform/PlatformHandle.cs — cross-cutting OS abstraction.
// =============================================================================
using System;
using System.Threading.Tasks;

using Nova.Ext;

namespace MyPlugin.Platform;

public sealed class PlatformHandle
{
    private readonly IPlatformBackend _backend;

    private PlatformHandle(IPlatformBackend backend) => _backend = backend;

    public static async Task<PlatformHandle> InitializeAsync(SetupContext ctx)
    {
        IPlatformBackend backend = Environment.OSVersion.Platform switch
        {
            PlatformID.Unix     => await LinuxBackend.InitializeAsync(ctx),
            PlatformID.MacOSX   => await MacBackend.InitializeAsync(ctx),
            PlatformID.Win32NT  => await WindowsBackend.InitializeAsync(ctx),
            _ => throw NovaError.NotAvailable($"unsupported platform: {Environment.OSVersion.Platform}"),
        };
        return new PlatformHandle(backend);
    }

    public Task<byte[]> ReadPackagedAssetAsync(string path)
        => _backend.ReadPackagedAssetAsync(path);

    internal IPlatformBackend Backend => _backend;
}

internal interface IPlatformBackend
{
    Task<string> ReadClipboardAsync();
    Task         WriteClipboardAsync(string text);
    Task<byte[]> ReadPackagedAssetAsync(string path);
}

public static class PlatformClipboard
{
    public static Task<string> ReadAsync(PlatformHandle h)              => h.Backend.ReadClipboardAsync();
    public static Task         WriteAsync(PlatformHandle h, string txt) => h.Backend.WriteClipboardAsync(txt);
}

// =============================================================================
// Extensions/Protocols/Protocols.cs — Protocols extension impl.
//
// Custom URL schemes routed to this plugin. Scheme names must be lowercase,
// kebab-case, prefixed with the plugin id; `nova plugin verify` enforces it.
// =============================================================================
using System.Threading.Tasks;

using Nova.Ext;
using Nova.Ext.Protocol;

namespace MyPlugin.Extensions.Protocols;

[NovaExtension(typeof(Plugin))]
public sealed class Protocols : IProtocols
{
    private readonly Plugin _plugin;
    public Protocols(Plugin plugin) => _plugin = plugin;

    [NovaProtocol(Scheme = "my-plugin-asset")]
    public async Task<ProtocolResponse> HandleAssetAsync(ProtocolRequest req)
    {
        var path  = req.Url.AbsolutePath.TrimStart('/');
        var bytes = await _plugin.State.Platform.ReadPackagedAssetAsync(path);
        return ProtocolResponse.Ok(bytes).ContentTypeFromPath(path);
    }
}

// =============================================================================
// tests/IntegrationTests.cs — xUnit tests against Nova.Testing's headless
// harness.
//
// The plugin assembly is referenced by the test project; the source-generated
// module initializer that registers the plugin runs the first time the
// assembly is touched. No explicit registration call here.
// =============================================================================
using System.Linq;
using System.Threading.Tasks;

using Nova.Ext;
using Nova.Testing;

using Xunit;

namespace MyPlugin.Tests;

public sealed class IntegrationTests
{
    [Fact]
    public async Task PingRoundTrips()
    {
        await using var app = await TestApp.Builder().BuildAsync();

        var echoed = await app.InvokeAsync<string>(
            $"{PluginInfo.Id}.ping",
            new { message = "hi" });

        Assert.Equal("hi", echoed);
    }

    [Fact]
    public async Task ReadWithoutPermissionIsDenied()
    {
        await using var app = await TestApp.Builder().BuildAsync();

        var ex = await Assert.ThrowsAsync<NovaException>(
            () => app.InvokeAsync<string>($"{PluginInfo.Id}.readClipboard"));

        Assert.Equal(NovaErrorKind.PermissionDenied, ex.Kind);
    }

    [Fact]
    public async Task ExtensionInventoryFindsEveryImplementedPoint()
    {
        await using var app = await TestApp.Builder().BuildAsync();

        var got = app.MountedExtensionPoints(PluginInfo.Id).OrderBy(x => x).ToArray();
        var want = new[] {
            "commands", "events", "lifecycle", "menus",
            "protocols", "themes", "widgets",
        };

        Assert.Equal(want, got);
    }
}

// =============================================================================
// extensions/commands/commands.go — Commands extension impl.
//
// init() registers a factory with the engine. The engine calls the factory
// at plugin-load time, passing the *Plugin so the extension struct gets a
// reference to the shared state.
//
// Each method named with the `Cmd*` prefix (or registered explicitly via
// the registration block in init()) is exposed to the host as
// `nova.plugins.<id>.<name>`. The codegen step harvests these by walking
// the AST.
// =============================================================================
package commands

import (
	"context"

	"github.com/nova-framework/nova/ext"

	myplugin "example.com/plugins/my-plugin"
)

type Commands struct {
	plugin *myplugin.Plugin
}

func init() {
	ext.RegisterCommands(myplugin.PluginID, func(p ext.Plugin) ext.Commands {
		return &Commands{plugin: p.(*myplugin.Plugin)}
	}, ext.CommandSpec{
		// (name, methodPtr, permission). Permissions match
		// permissions/default.toml. The codegen verifies the
		// pairs against the source AST.
		"readClipboard":  {Method: "ReadClipboard",  Permission: "allow-read-clipboard"},
		"writeClipboard": {Method: "WriteClipboard", Permission: "allow-write-clipboard"},
		"ping":           {Method: "Ping"},
	})
}

// ── readClipboard ──────────────────────────────────────────────────────────
func (c *Commands) ReadClipboard(ctx context.Context) (string, error) {
	return read(ctx, c.plugin.State())
}

// ── writeClipboard ─────────────────────────────────────────────────────────
func (c *Commands) WriteClipboard(ctx context.Context, text string, w ext.Window) error {
	return write(ctx, c.plugin.State(), text, w)
}

// ── ping ───────────────────────────────────────────────────────────────────
// Sync, no permission. Smoke test for the IPC plumbing.
func (c *Commands) Ping(_ context.Context, message string) (string, error) {
	return message, nil
}

// Marker — see nova/ext.Commands interface comment.
func (c *Commands) NovaCommandsMarker() {}

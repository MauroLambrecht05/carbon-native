// =============================================================================
// extensions/lifecycle/lifecycle.go — Lifecycle extension impl.
//
// Hooks into the engine lifecycle. Implement only the methods you need;
// every hook method is optional. The engine checks the struct for each
// expected method via reflection at registration time and skips absent ones.
// =============================================================================
package lifecycle

import (
	"context"

	"github.com/nova-framework/nova/ext"
	"github.com/nova-framework/nova/log"

	myplugin "example.com/plugins/my-plugin"
)

type Lifecycle struct{ plugin *myplugin.Plugin }

func init() {
	ext.RegisterLifecycle(myplugin.PluginID, func(p ext.Plugin) ext.Lifecycle {
		return &Lifecycle{plugin: p.(*myplugin.Plugin)}
	})
}

// OnLoad runs on the engine runtime, after the runtime is up but before any
// extension method is called. Spawn watchers and open OS handles here, not
// in the Plugin constructor.
func (l *Lifecycle) OnLoad(ctx context.Context, _ ext.SetupContext) error {
	log.Info(ctx, "plugin loaded", "id", myplugin.PluginID)
	return nil
}

// OnWindowEvent fires for every window event. Hot path — filter aggressively.
func (l *Lifecycle) OnWindowEvent(_ context.Context, evt ext.WindowEvent) {
	switch evt.Kind {
	case ext.WindowFocusGained:
		log.Trace(context.Background(), "focus gained — clipboard re-poll scheduled")
	case ext.WindowCloseRequested:
		log.Debug(context.Background(), "close requested")
	}
}

// OnShutdown is the last chance to flush. The engine awards a bounded
// budget; long-running flushes should already be in flight.
func (l *Lifecycle) OnShutdown(ctx context.Context, reason ext.ShutdownReason) error {
	log.Info(ctx, "plugin shutting down", "id", myplugin.PluginID, "reason", reason)
	return nil
}

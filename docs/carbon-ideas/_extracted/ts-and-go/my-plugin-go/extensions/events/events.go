// =============================================================================
// extensions/events/events.go — Events extension impl.
//
// Declarative. init() registers the typed channel; emission happens from
// command handlers via Window.Emit. Declaring it here gives the engine
// the payload type, the event name, and a codegen anchor for the host's
// generated TS surface.
// =============================================================================
package events

import (
	"github.com/nova-framework/nova/ext"

	myplugin "example.com/plugins/my-plugin"
)

func init() {
	ext.RegisterEvents(myplugin.PluginID, ext.EventSpec{
		"clipboard:changed": ext.EventDecl{
			Payload: ClipboardChanged{},
		},
	})
}

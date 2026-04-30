// =============================================================================
// plugin.go — package myplugin.
//
// The top-level package. Defines the Plugin struct (state container) and
// underscore-imports every extension package so their init()s run.
//
// Adding an extension is two steps: create the folder + add an underscore
// import below. Removing one is removing the import line.
// =============================================================================
package myplugin

//go:generate nova-plugin-codegen -emit pluginid_generated.go

import (
	"context"
	"sync"

	"github.com/nova-framework/nova/ext"

	// ─── extension packages (init-only imports) ─────────────────────────
	// Each import below pulls one extensions/<name>/<name>.go into the
	// build, and its init() registers with the engine.
	_ "example.com/plugins/my-plugin/extensions/commands"
	_ "example.com/plugins/my-plugin/extensions/events"
	_ "example.com/plugins/my-plugin/extensions/lifecycle"
	_ "example.com/plugins/my-plugin/extensions/menus"
	_ "example.com/plugins/my-plugin/extensions/protocols"
	_ "example.com/plugins/my-plugin/extensions/themes"
	_ "example.com/plugins/my-plugin/extensions/widgets"

	"example.com/plugins/my-plugin/platform"
)

// Plugin is the engine-instantiated entry point. Extension structs in
// extensions/* receive a *Plugin via the factories registered in their
// init()s.
type Plugin struct {
	state *State
}

func (p *Plugin) State() *State { return p.state }

// State held for the entire app lifetime. Fields locked by the embedded
// mutex — extension methods can fire concurrently on the engine's runtime.
type State struct {
	Platform *platform.Handle

	mu             sync.Mutex
	lastClipboard  string
	hasClipboard   bool
}

// UpdateLastClipboard atomically replaces the last-seen clipboard value,
// returning true if it changed. Used by command handlers to debounce events.
func (s *State) UpdateLastClipboard(next string) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.hasClipboard && s.lastClipboard == next {
		return false
	}
	s.hasClipboard, s.lastClipboard = true, next
	return true
}

// Engine-invoked constructor. Runs once on the engine runtime, after the
// runtime is up but before any extension method is called.
func init() {
	ext.RegisterPlugin(PluginID, func(ctx ext.SetupContext) (ext.Plugin, error) {
		ph, err := platform.Initialize(ctx)
		if err != nil {
			return nil, err
		}
		return &Plugin{state: &State{Platform: ph}}, nil
	})
}

// Compile-time assertion that *Plugin satisfies ext.Plugin.
var _ ext.Plugin = (*Plugin)(nil)

// _ keeps ctx import warnings away during scaffold time.
var _ = context.TODO

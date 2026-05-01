// =============================================================================
// extensions/widgets/widgets.go — Widgets extension impl.
// =============================================================================
package widgets

import (
	"github.com/nova-framework/nova/ext"

	myplugin "example.com/plugins/my-plugin"
)

func init() {
	ext.RegisterWidgets(myplugin.PluginID, ext.WidgetSpec{
		"gauge": ext.WidgetDecl{
			Impl:  func() ext.Widget { return &GaugeWidget{} },
			Props: GaugeProps{},
		},
	})
}

// =============================================================================
// extensions/themes/themes.go — Themes extension impl.
// =============================================================================
package themes

import (
	"github.com/nova-framework/nova/ext"

	myplugin "example.com/plugins/my-plugin"
)

func init() {
	ext.RegisterThemes(myplugin.PluginID, ext.ThemeSpec{
		{Name: "Solarized Dark",  Path: "solarized-dark.json"},
		{Name: "Solarized Light", Path: "solarized-light.json"},
	})
}

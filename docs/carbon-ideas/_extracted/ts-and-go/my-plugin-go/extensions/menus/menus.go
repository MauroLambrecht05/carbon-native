// =============================================================================
// extensions/menus/menus.go — Menus extension impl.
// =============================================================================
package menus

import (
	"github.com/nova-framework/nova/ext"

	myplugin "example.com/plugins/my-plugin"
)

type Menus struct{ plugin *myplugin.Plugin }

func init() {
	ext.RegisterMenus(myplugin.PluginID, func(p ext.Plugin) ext.Menus {
		return &Menus{plugin: p.(*myplugin.Plugin)}
	})
}

func (m *Menus) Contributions() []ext.MenuItem {
	id := m.plugin.ID()
	return []ext.MenuItem{
		{
			ID:       "clipboard.read",
			Title:    "Read Clipboard",
			Command:  id + ".readClipboard",
			Location: ext.AppMenuLocation("Edit"),
			Group:    "clipboard",
			Order:    10,
		},
		{
			ID:       "clipboard.paste-as",
			Title:    "Paste As\u2026",
			Command:  id + ".writeClipboard",
			Location: ext.ContextMenuLocation("editor.text"),
			When:     "editorHasSelection",
		},
	}
}

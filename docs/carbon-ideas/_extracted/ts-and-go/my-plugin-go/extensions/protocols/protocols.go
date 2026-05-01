// =============================================================================
// extensions/protocols/protocols.go — Protocols extension impl.
//
// Custom URL schemes routed to this plugin. Scheme names must be lowercase,
// kebab-case, prefixed with the plugin id; `nova plugin verify` enforces
// this.
// =============================================================================
package protocols

import (
	"context"
	"strings"

	"github.com/nova-framework/nova/ext"

	myplugin "example.com/plugins/my-plugin"
)

type Protocols struct{ plugin *myplugin.Plugin }

func init() {
	ext.RegisterProtocols(myplugin.PluginID, func(p ext.Plugin) ext.Protocols {
		return &Protocols{plugin: p.(*myplugin.Plugin)}
	}, ext.ProtocolSpec{
		"my-plugin-asset": "HandleAsset",
	})
}

func (p *Protocols) HandleAsset(ctx context.Context, req ext.ProtocolRequest) (ext.ProtocolResponse, error) {
	path := strings.TrimPrefix(req.URL.Path, "/")
	bytes, err := p.plugin.State().Platform.ReadPackagedAsset(ctx, path)
	if err != nil {
		return ext.ProtocolResponse{}, err
	}
	return ext.ProtocolResponse{
		Status:               200,
		Body:                 bytes,
		ContentTypeFromPath:  path,
	}, nil
}

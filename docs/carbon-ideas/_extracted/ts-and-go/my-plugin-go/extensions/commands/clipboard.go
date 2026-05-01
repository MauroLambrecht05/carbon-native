// =============================================================================
// extensions/commands/clipboard.go — handler bodies.
// =============================================================================
package commands

import (
	"context"
	"fmt"
	"time"

	"github.com/nova-framework/nova/ext"

	myplugin "example.com/plugins/my-plugin"
	"example.com/plugins/my-plugin/extensions/events"
	"example.com/plugins/my-plugin/platform"
)

const maxClipboardBytes = 8 * 1024 * 1024

func read(ctx context.Context, state *myplugin.State) (string, error) {
	return platform.Clipboard.Read(ctx, state.Platform)
}

func write(ctx context.Context, state *myplugin.State, text string, w ext.Window) error {
	if len(text) > maxClipboardBytes {
		return ext.InvalidArgumentError(fmt.Sprintf("text exceeds %d bytes", maxClipboardBytes))
	}

	if err := platform.Clipboard.Write(ctx, state.Platform, text); err != nil {
		return err
	}

	if state.UpdateLastClipboard(text) {
		return w.Emit(ctx, "clipboard:changed", events.ClipboardChanged{
			Contents:    text,
			TimestampMs: uint64(time.Now().UnixMilli()),
		})
	}
	return nil
}

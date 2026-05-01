// =============================================================================
// platform/platform.go — cross-cutting OS abstraction.
//
// Per-OS files (linux.go / macos.go / windows.go) use Go build tags and
// each provides a `Backend` struct with the same shape. Go's build
// constraints replace the `cfg(target_os = "...")` of Rust/C++/Zig.
// =============================================================================
package platform

import (
	"context"

	"github.com/nova-framework/nova/ext"
)

type Handle struct {
	Backend backend
}

func Initialize(ctx ext.SetupContext) (*Handle, error) {
	b, err := newBackend(ctx)
	if err != nil {
		return nil, err
	}
	return &Handle{Backend: b}, nil
}

func (h *Handle) ReadPackagedAsset(ctx context.Context, path string) ([]byte, error) {
	return h.Backend.ReadPackagedAsset(ctx, path)
}

// Clipboard is the subsystem facade. Command handlers call into this.
var Clipboard = clipboardSubsystem{}

type clipboardSubsystem struct{}

func (clipboardSubsystem) Read(ctx context.Context, h *Handle) (string, error) {
	return h.Backend.ReadClipboard(ctx)
}
func (clipboardSubsystem) Write(ctx context.Context, h *Handle, text string) error {
	return h.Backend.WriteClipboard(ctx, text)
}

// backend is the per-OS interface every linux.go/macos.go/windows.go must
// satisfy. Build tags ensure exactly one implementation links.
type backend interface {
	ReadClipboard(context.Context) (string, error)
	WriteClipboard(context.Context, string) error
	ReadPackagedAsset(context.Context, string) ([]byte, error)
}

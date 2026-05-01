//go:build linux

// =============================================================================
// platform/linux.go — linux backend.
//
// Real impl talks to X11/Wayland clipboards on a dedicated goroutine. Stub
// here.
// =============================================================================
package platform

import (
	"context"

	"github.com/nova-framework/nova/ext"
)

type linuxBackend struct{}

func newBackend(_ ext.SetupContext) (backend, error) {
	return &linuxBackend{}, nil
}

func (b *linuxBackend) ReadClipboard(_ context.Context) (string, error) {
	return "", ext.NotAvailableError("linux clipboard not yet implemented")
}

func (b *linuxBackend) WriteClipboard(_ context.Context, _ string) error {
	return ext.NotAvailableError("linux clipboard not yet implemented")
}

func (b *linuxBackend) ReadPackagedAsset(_ context.Context, _ string) ([]byte, error) {
	return nil, ext.NotAvailableError("packaged assets not yet implemented")
}

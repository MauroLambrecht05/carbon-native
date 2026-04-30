// =============================================================================
// tests/integration_test.go — integration tests against the headless harness.
//
// Importing the plugin's main package pulls every extension package's init()
// into the test binary too, so the plugin is registered before the test
// runs.
// =============================================================================
package myplugin_test

import (
	"context"
	"errors"
	"sort"
	"testing"

	"github.com/nova-framework/nova/ext"
	"github.com/nova-framework/nova/testing/testapp"

	myplugin "example.com/plugins/my-plugin"
)

func TestPingRoundTrips(t *testing.T) {
	app, err := testapp.New().Build(context.Background())
	if err != nil {
		t.Fatalf("test app: %v", err)
	}
	defer app.Close()

	var echoed string
	if err := app.Invoke(context.Background(), myplugin.PluginID+".ping",
		map[string]any{"message": "hi"}, &echoed); err != nil {
		t.Fatalf("invoke: %v", err)
	}
	if echoed != "hi" {
		t.Fatalf("got %q, want hi", echoed)
	}
}

func TestReadWithoutPermissionIsDenied(t *testing.T) {
	app, _ := testapp.New().Build(context.Background())
	defer app.Close()

	var out string
	err := app.Invoke(context.Background(), myplugin.PluginID+".readClipboard", nil, &out)
	if !errors.Is(err, ext.ErrPermissionDenied) {
		t.Fatalf("got %v, want ErrPermissionDenied", err)
	}
}

func TestExtensionInventoryFindsEveryImplementedPoint(t *testing.T) {
	app, _ := testapp.New().Build(context.Background())
	defer app.Close()

	got := app.MountedExtensionPoints(myplugin.PluginID)
	want := []string{
		"commands", "events", "lifecycle", "menus",
		"protocols", "themes", "widgets",
	}
	sort.Strings(got)
	sort.Strings(want)
	if len(got) != len(want) {
		t.Fatalf("got %v, want %v", got, want)
	}
	for i := range got {
		if got[i] != want[i] {
			t.Fatalf("got %v, want %v", got, want)
		}
	}
}

// =============================================================================
// tests/integration.cpp — exercises the IPC plumbing against nova's
// headless test harness. The harness boots the engine with a stubbed
// renderer; extension impls run for real.
//
// The plugin is NOT explicitly registered here — it's already submitted to
// the inventory by linking against this target. Same mechanism as
// production.
// =============================================================================
#include <cassert>

#include <nova/testing.hpp>

int main() {
    auto app = nova::testing::TestApp::builder().build_sync();

    // ping round-trips
    {
        auto echoed = app.invoke<std::string>(
            "my-plugin.ping", nova::json{{"message", "hi"}}).get();
        assert(echoed == "hi");
    }

    // calls without permission are rejected
    {
        auto result = app.invoke<std::string>(
            "my-plugin.readClipboard", nova::json{});
        try { result.get(); assert(false && "expected error"); }
        catch (const nova::Error& e) {
            assert(e.is_permission_denied());
        }
    }

    // every extension folder under src/extensions/ should have produced a
    // mounted extension point.
    {
        auto mounted = app.mounted_extension_points("my-plugin");
        std::vector<std::string> want{
            "commands", "events", "lifecycle", "menus",
            "protocols", "themes", "widgets",
        };
        std::sort(mounted.begin(), mounted.end());
        std::sort(want.begin(), want.end());
        assert(mounted == want);
    }

    return 0;
}

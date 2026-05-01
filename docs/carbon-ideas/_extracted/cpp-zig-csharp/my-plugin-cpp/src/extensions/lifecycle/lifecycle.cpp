// =============================================================================
// extensions/lifecycle/lifecycle.cpp — Lifecycle extension impl.
//
// Hooks into the engine lifecycle. Implement only the methods you need —
// every method has a do-nothing default. Lifecycle is the only place
// engine-internal events flow into the plugin without being wrapped in an
// IPC roundtrip.
// =============================================================================
#include "../../plugin.hpp"

#include <nova/extension.hpp>
#include <nova/lifecycle.hpp>

namespace my_plugin::ext::lifecycle {

class Lifecycle : public nova::ext::Lifecycle {
public:
    explicit Lifecycle(Plugin& p) : plugin_(p) {}

    nova::Task<void> on_load(nova::ext::SetupContext&) override {
        nova::log::info("plugin {} loaded", plugin_.id());
        co_return;
    }

    void on_window_event(const nova::ext::lifecycle::WindowEvent& evt) override {
        // Hot path — filter aggressively.
        switch (evt.kind()) {
            case nova::ext::lifecycle::WindowEvent::Kind::FocusGained:
                nova::log::trace("focus gained — clipboard re-poll scheduled");
                break;
            case nova::ext::lifecycle::WindowEvent::Kind::CloseRequested:
                nova::log::debug("close requested");
                break;
            default: break;
        }
    }

    nova::Task<void> on_shutdown(nova::ext::lifecycle::ShutdownReason r) override {
        nova::log::info("plugin {} shutting down: {}", plugin_.id(), r);
        co_return;
    }

private:
    Plugin& plugin_;
};

}  // namespace my_plugin::ext::lifecycle

NOVA_EXTENSION(my_plugin::Plugin, my_plugin::ext::lifecycle::Lifecycle);

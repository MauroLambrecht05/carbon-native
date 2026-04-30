// =============================================================================
// extensions/events/events.cpp — Events extension impl.
//
// Purely declarative. Actual emission happens from inside command handlers
// via Window::emit. Declaring an event here gives the engine three things:
//   1. payload type (compile-time validated emit calls),
//   2. event name (the TS subscription helper has something to listen for),
//   3. codegen anchor (host's nova.plugins.d.ts gets onClipboardChanged).
// =============================================================================
#include "../../plugin.hpp"
#include "payloads.hpp"

#include <nova/extension.hpp>

namespace my_plugin::ext::events {

class Events : public nova::ext::Events {
public:
    explicit Events(Plugin&) {}

    NOVA_EVENT(name = "clipboard:changed", payload = ClipboardChanged)
    static void declare_clipboard_changed() {}
};

}  // namespace my_plugin::ext::events

NOVA_EXTENSION(my_plugin::Plugin, my_plugin::ext::events::Events);

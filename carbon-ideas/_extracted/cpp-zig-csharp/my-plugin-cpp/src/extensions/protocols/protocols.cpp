// =============================================================================
// extensions/protocols/protocols.cpp — Protocols extension impl.
//
// Custom URL schemes the engine routes to this plugin. Each scheme name
// must be lowercase, kebab-case, prefixed with the plugin id;
// `nova plugin verify` enforces this.
// =============================================================================
#include "../../plugin.hpp"

#include <nova/extension.hpp>
#include <nova/protocol.hpp>

namespace my_plugin::ext::protocols {

class Protocols : public nova::ext::Protocols {
public:
    explicit Protocols(Plugin& p) : plugin_(p) {}

    NOVA_PROTOCOL(scheme = "my-plugin-asset")
    nova::Task<nova::ext::protocol::Response>
    handle_asset(nova::ext::protocol::Request req) {
        const auto path = std::string{req.url().path()}.substr(1);  // strip '/'
        auto bytes = co_await plugin_.state().platform.read_packaged_asset(path);
        co_return nova::ext::protocol::Response::ok(std::move(bytes))
            .content_type_from_path(path);
    }

private:
    Plugin& plugin_;
};

}  // namespace my_plugin::ext::protocols

NOVA_EXTENSION(my_plugin::Plugin, my_plugin::ext::protocols::Protocols);

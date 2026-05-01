// =============================================================================
// plugin.cpp — Plugin construction and registration.
//
// `NOVA_PLUGIN(my_plugin::Plugin)` expands roughly to:
//
//   namespace { struct Registrar {
//       Registrar() {
//           nova::ext::registry().submit({
//               .id          = NOVA_PLUGIN_ID,   // from generated header
//               .constructor = &Plugin::create,
//           });
//       }
//   } registrar_; }
//
// The static-init runs at process startup; the engine pulls every submitted
// record when `nova::App::run()` is called. There is no explicit
// `App.plugin(...)` call to maintain on the host side.
// =============================================================================
#include "plugin.hpp"

#include <nova_plugin_id.h>   // generated; defines NOVA_PLUGIN_ID
#include <nova/registry.hpp>

namespace my_plugin {

nova::Task<std::unique_ptr<Plugin>>
Plugin::create(nova::ext::SetupContext& ctx) {
    auto state      = std::make_unique<State>();
    state->platform = co_await PlatformHandle::initialize(ctx);
    co_return std::unique_ptr<Plugin>(new Plugin(std::move(state)));
}

}  // namespace my_plugin

// id == folder name. The token below comes from the build-time-generated
// header — there is no string literal anywhere in the source tree.
NOVA_PLUGIN(my_plugin::Plugin);

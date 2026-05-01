// =============================================================================
// plugin.hpp — Plugin class declaration.
//
// The Plugin class is purely a state container. Extension impls live in
// separate classes under `src/extensions/<name>/` and receive a reference to
// this Plugin via constructor injection. This keeps multiple inheritance off
// the table and matches the folder-per-extension layout exactly.
// =============================================================================
#pragma once

#include <memory>
#include <mutex>
#include <optional>
#include <string>

#include <nova/plugin.hpp>

#include "platform/platform.hpp"

namespace my_plugin {

// -----------------------------------------------------------------------------
// State held for the entire app lifetime. Anything an extension impl needs to
// remember between calls lives here. Locked by `std::mutex` because
// extension methods can fire concurrently on the engine's thread pool.
// -----------------------------------------------------------------------------
struct State {
    PlatformHandle platform;

    // Last clipboard value observed; used to debounce `clipboard:changed`.
    std::mutex                 last_clipboard_mu;
    std::optional<std::string> last_clipboard;
};

// -----------------------------------------------------------------------------
// Plugin — engine-instantiated entry point. The macro `NOVA_PLUGIN(...)` in
// `plugin.cpp` registers the type with the engine's static inventory and
// derives the runtime id from the build-time-generated `nova_plugin_id.h`.
// -----------------------------------------------------------------------------
class Plugin final : public nova::Plugin {
public:
    static nova::Task<std::unique_ptr<Plugin>>
    create(nova::ext::SetupContext& ctx);

    State&       state()       noexcept { return *state_; }
    const State& state() const noexcept { return *state_; }

private:
    explicit Plugin(std::unique_ptr<State> state) : state_(std::move(state)) {}

    std::unique_ptr<State> state_;
};

}  // namespace my_plugin

// =============================================================================
// clipboard.hpp — implementation helpers for the Commands extension.
//
// Kept out of `commands.cpp` so the extension impl reads as a clean dispatch
// table. Group commands by topic — one header/impl pair per cluster — once
// you have more than a handful.
// =============================================================================
#pragma once

#include <string>
#include <string_view>

#include <nova/task.hpp>

namespace my_plugin {
struct State;
}

namespace nova::ext { class Window; }

namespace my_plugin::ext::commands::clipboard {

nova::Task<std::string>
read(State& state);

nova::Task<void>
write(State& state, std::string text, nova::ext::Window& window);

}  // namespace my_plugin::ext::commands::clipboard

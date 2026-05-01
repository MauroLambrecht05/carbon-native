#include "clipboard.hpp"

#include <chrono>
#include <stdexcept>

#include <nova/extension.hpp>

#include "../../plugin.hpp"
#include "../../platform/platform.hpp"
#include "../events/payloads.hpp"

namespace my_plugin::ext::commands::clipboard {

namespace {
constexpr std::size_t kMaxClipboardBytes = 8 * 1024 * 1024;

std::uint64_t now_ms() {
    using namespace std::chrono;
    return duration_cast<milliseconds>(
        system_clock::now().time_since_epoch()).count();
}
}  // namespace

nova::Task<std::string>
read(State& state) {
    co_return co_await platform::clipboard::read(state.platform);
}

nova::Task<void>
write(State& state, std::string text, nova::ext::Window& window) {
    if (text.size() > kMaxClipboardBytes) {
        throw nova::Error::invalid_argument(
            "text exceeds " + std::to_string(kMaxClipboardBytes) + " bytes");
    }

    co_await platform::clipboard::write(state.platform, text);

    // Debounced emit. The payload type lives next to the Events impl so the
    // codegen can mirror it to TS in one place.
    {
        std::scoped_lock lock(state.last_clipboard_mu);
        if (state.last_clipboard.has_value() && *state.last_clipboard == text) {
            co_return;
        }
        state.last_clipboard = text;
    }

    window.emit("clipboard:changed",
                ext::events::ClipboardChanged{
                    .contents     = std::move(text),
                    .timestamp_ms = now_ms(),
                });
}

}  // namespace my_plugin::ext::commands::clipboard

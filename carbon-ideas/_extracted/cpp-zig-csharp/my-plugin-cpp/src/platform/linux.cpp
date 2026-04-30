// =============================================================================
// platform/linux.cpp — linux backend.
//
// Real impl talks to X11/Wayland via a clipboard library on a dedicated
// thread. Stub here.
// =============================================================================
#if defined(__linux__)

#include "platform.hpp"

#include <nova/error.hpp>

namespace my_plugin {

class PlatformBackend {};  // empty stub

nova::Task<PlatformHandle>
PlatformHandle::initialize(nova::ext::SetupContext&) {
    PlatformHandle h;
    h.backend_ = std::make_shared<PlatformBackend>();
    co_return h;
}

nova::Task<std::string> PlatformHandle::read_clipboard() {
    throw nova::Error::not_available("linux clipboard not yet implemented");
    co_return "";
}

nova::Task<void> PlatformHandle::write_clipboard(std::string_view) {
    throw nova::Error::not_available("linux clipboard not yet implemented");
    co_return;
}

nova::Task<std::vector<uint8_t>>
PlatformHandle::read_packaged_asset(std::string_view) {
    throw nova::Error::not_available("packaged assets not yet implemented");
    co_return {};
}

namespace platform::clipboard {
nova::Task<std::string> read(PlatformHandle& h)                     { return h.read_clipboard(); }
nova::Task<void>        write(PlatformHandle& h, std::string_view t){ return h.write_clipboard(t); }
}

}  // namespace my_plugin

#endif  // __linux__

// =============================================================================
// platform/platform.hpp — cross-cutting OS abstraction.
// =============================================================================
#pragma once

#include <cstdint>
#include <string>
#include <vector>

#include <nova/task.hpp>

namespace nova::ext { class SetupContext; }

namespace my_plugin {

class PlatformBackend;  // forward; impl chosen by .cpp dispatch

class PlatformHandle {
public:
    static nova::Task<PlatformHandle> initialize(nova::ext::SetupContext& ctx);

    nova::Task<std::string>          read_clipboard();
    nova::Task<void>                 write_clipboard(std::string_view text);
    nova::Task<std::vector<uint8_t>> read_packaged_asset(std::string_view path);

private:
    std::shared_ptr<PlatformBackend> backend_;
};

namespace platform::clipboard {
nova::Task<std::string> read(PlatformHandle& h);
nova::Task<void>        write(PlatformHandle& h, std::string_view text);
}

}  // namespace my_plugin

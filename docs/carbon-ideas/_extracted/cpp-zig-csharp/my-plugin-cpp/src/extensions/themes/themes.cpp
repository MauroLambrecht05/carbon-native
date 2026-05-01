// =============================================================================
// extensions/themes/themes.cpp — Themes extension impl.
// =============================================================================
#include "../../plugin.hpp"

#include <nova/extension.hpp>

namespace my_plugin::ext::themes {

class Themes : public nova::ext::Themes {
public:
    explicit Themes(Plugin&) {}

    // One NOVA_THEME per shipped theme. `path` is relative to assets/themes.
    NOVA_THEME(name = "Solarized Dark",  path = "solarized-dark.json")
    static void declare_solarized_dark() {}

    NOVA_THEME(name = "Solarized Light", path = "solarized-light.json")
    static void declare_solarized_light() {}
};

}  // namespace my_plugin::ext::themes

NOVA_EXTENSION(my_plugin::Plugin, my_plugin::ext::themes::Themes);

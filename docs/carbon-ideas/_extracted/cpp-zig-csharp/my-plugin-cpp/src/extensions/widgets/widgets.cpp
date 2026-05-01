// =============================================================================
// extensions/widgets/widgets.cpp — Widgets extension impl.
// =============================================================================
#include "../../plugin.hpp"
#include "gauge.hpp"

#include <nova/extension.hpp>

namespace my_plugin::ext::widgets {

class Widgets : public nova::ext::Widgets {
public:
    explicit Widgets(Plugin&) {}

    // One NOVA_WIDGET per widget contributed. The macro registers the
    // widget's tag under the plugin's namespace, hooks it into the renderer
    // element registry, and emits a JSX type augmentation into the host's
    // generated TS surface.
    NOVA_WIDGET(tag = "gauge", impl_ = GaugeWidget)
    static void declare_gauge() {}
};

}  // namespace my_plugin::ext::widgets

NOVA_EXTENSION(my_plugin::Plugin, my_plugin::ext::widgets::Widgets);

// =============================================================================
// gauge.hpp — GaugeWidget declaration.
//
// Widget classes inherit `nova::ext::widget::Widget<Props>` and override
// `layout` and `paint`. The engine instantiates and updates them; widget
// authors never touch the `new`/`delete` lifecycle.
// =============================================================================
#pragma once

#include <optional>
#include <string>

#include <nova/serde.hpp>
#include <nova/widget.hpp>

namespace my_plugin::ext::widgets {

NOVA_SERIALIZABLE(GaugeProps) {
    float                       value;
    float                       min     = 0.0f;
    float                       max     = 1.0f;
    std::optional<std::string>  accent;            // "#rrggbb"

    NOVA_FIELDS(
        NOVA_FIELD(value,  "value"),
        NOVA_FIELD(min,    "min"),
        NOVA_FIELD(max,    "max"),
        NOVA_FIELD(accent, "accent")
    )
};

class GaugeWidget final : public nova::ext::widget::Widget<GaugeProps> {
public:
    using Widget::Widget;

    nova::ext::widget::Size
    layout(const nova::ext::widget::LayoutContext& ctx,
           nova::ext::widget::Constraints           constraints) override;

    void
    paint(nova::skia::Canvas& canvas,
          const nova::ext::widget::PaintContext& ctx) override;
};

}  // namespace my_plugin::ext::widgets

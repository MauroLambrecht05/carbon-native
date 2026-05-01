#include "gauge.hpp"

#include <algorithm>
#include <cstdint>

#include <nova/skia.hpp>

namespace my_plugin::ext::widgets {

namespace {

std::optional<nova::skia::Color>
parse_color(const std::optional<std::string>& spec) {
    if (!spec || spec->size() != 7 || (*spec)[0] != '#') return std::nullopt;
    auto hex = [&](std::size_t i) {
        return static_cast<std::uint8_t>(std::stoi(spec->substr(i, 2), nullptr, 16));
    };
    return nova::skia::Color::from_rgb(hex(1), hex(3), hex(5));
}

}  // namespace

nova::ext::widget::Size
GaugeWidget::layout(const nova::ext::widget::LayoutContext&,
                    nova::ext::widget::Constraints constraints) {
    const auto side = std::min(constraints.max.width, constraints.max.height);
    return {side, side};
}

void
GaugeWidget::paint(nova::skia::Canvas& canvas,
                   const nova::ext::widget::PaintContext& ctx) {
    using namespace nova::skia;

    const auto bounds       = ctx.bounds();
    const auto stroke_width = std::min(bounds.width(), bounds.height()) * 0.08f;
    const auto radius       = (std::min(bounds.width(), bounds.height()) - stroke_width) * 0.5f;
    const auto center       = bounds.center();

    Paint track;
    track.set_color(Color::from_rgb(0x33, 0x33, 0x38));
    track.set_anti_alias(true);
    track.set_style(PaintStyle::Stroke);
    track.set_stroke_width(stroke_width);
    canvas.draw_circle(center, radius, track);

    const auto progress = std::clamp(
        (props().value - props().min) / (props().max - props().min), 0.0f, 1.0f);

    Paint fill;
    fill.set_color(parse_color(props().accent).value_or(Color::from_rgb(0x3b, 0x82, 0xf6)));
    fill.set_anti_alias(true);
    fill.set_style(PaintStyle::Stroke);
    fill.set_stroke_width(stroke_width);
    fill.set_stroke_cap(StrokeCap::Round);
    canvas.draw_arc(bounds.inset(stroke_width / 2.0f), -90.0f, progress * 360.0f, false, fill);
}

}  // namespace my_plugin::ext::widgets

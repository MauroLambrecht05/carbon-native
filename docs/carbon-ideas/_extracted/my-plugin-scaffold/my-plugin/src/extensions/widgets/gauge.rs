//! `GaugeWidget` — a circular progress indicator.
//!
//! Demonstrates the canonical Widget shape: typed props, a layout pass, and
//! a synchronous paint that draws to the engine's Skia canvas.

use serde::{Deserialize, Serialize};

use nova::ext::widget::{Constraints, LayoutContext, PaintContext, Size, Widget};
use nova_skia::{Canvas, Color, Paint, PaintStyle, Path, StrokeCap};

// =============================================================================
// Props
// =============================================================================

/// Props deserialized from the JSX attribute bag. Field names use camelCase
/// on the wire; serde's rename handles the conversion. The codegen mirrors
/// this struct into TS as the `<my-plugin:gauge>` element's prop type.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GaugeProps {
    pub value: f32,
    #[serde(default = "default_min")]
    pub min: f32,
    #[serde(default = "default_max")]
    pub max: f32,
    /// Optional `#rrggbb` accent color. Falls back to a default blue.
    #[serde(default)]
    pub accent: Option<String>,
}

fn default_min() -> f32 { 0.0 }
fn default_max() -> f32 { 1.0 }

// =============================================================================
// Widget
// =============================================================================

pub struct GaugeWidget {
    props: GaugeProps,
}

impl Widget for GaugeWidget {
    type Props = GaugeProps;

    fn create(props: Self::Props) -> Self {
        Self { props }
    }

    fn update(&mut self, props: Self::Props) {
        self.props = props;
    }

    fn layout(&self, _ctx: &LayoutContext, constraints: Constraints) -> Size {
        let side = constraints.max.width.min(constraints.max.height);
        Size::new(side, side)
    }

    fn paint(&self, canvas: &mut Canvas, ctx: &PaintContext) {
        let bounds = ctx.bounds();
        let stroke_width = bounds.width().min(bounds.height()) * 0.08;
        let radius = (bounds.width().min(bounds.height()) - stroke_width) * 0.5;
        let center = bounds.center();

        // background track
        let mut track = Paint::default();
        track.set_color(Color::from_rgb(0x33, 0x33, 0x38));
        track.set_anti_alias(true);
        track.set_style(PaintStyle::Stroke);
        track.set_stroke_width(stroke_width);

        let mut path = Path::new();
        path.add_circle(center, radius);
        canvas.draw_path(&path, &track);

        // foreground arc
        let progress = ((self.props.value - self.props.min)
            / (self.props.max - self.props.min))
            .clamp(0.0, 1.0);
        let sweep = progress * 360.0;

        let mut fill = Paint::default();
        fill.set_color(parse_color(self.props.accent.as_deref())
            .unwrap_or(Color::from_rgb(0x3b, 0x82, 0xf6)));
        fill.set_anti_alias(true);
        fill.set_style(PaintStyle::Stroke);
        fill.set_stroke_width(stroke_width);
        fill.set_stroke_cap(StrokeCap::Round);

        canvas.draw_arc(bounds.inset(stroke_width / 2.0), -90.0, sweep, false, &fill);
    }
}

fn parse_color(spec: Option<&str>) -> Option<Color> {
    let s = spec?.strip_prefix('#')?;
    if s.len() != 6 { return None; }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(Color::from_rgb(r, g, b))
}

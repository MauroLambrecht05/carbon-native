// =============================================================================
// extensions/widgets/gauge.go — GaugeWidget implementation.
// =============================================================================
package widgets

import (
	"strconv"

	"github.com/nova-framework/nova/ext"
	"github.com/nova-framework/nova/skia"
)

type GaugeProps struct {
	Value  float32  `json:"value"`
	Min    float32  `json:"min,omitempty"`
	Max    float32  `json:"max,omitempty"`
	Accent *string  `json:"accent,omitempty"` // "#rrggbb"
}

type GaugeWidget struct {
	props GaugeProps
}

func (g *GaugeWidget) SetProps(props any) error {
	if p, ok := props.(GaugeProps); ok {
		// Apply defaults — Go's zero values (0,0) coincide with what we want
		// for value/min, but max should default to 1.
		if p.Max == 0 {
			p.Max = 1
		}
		g.props = p
		return nil
	}
	return ext.InvalidArgumentError("expected GaugeProps")
}

func (g *GaugeWidget) Layout(_ ext.LayoutContext, c ext.Constraints) ext.Size {
	side := minF(c.Max.Width, c.Max.Height)
	return ext.Size{Width: side, Height: side}
}

func (g *GaugeWidget) Paint(canvas *skia.Canvas, ctx ext.PaintContext) {
	bounds := ctx.Bounds()
	stroke := minF(bounds.Width(), bounds.Height()) * 0.08
	radius := (minF(bounds.Width(), bounds.Height()) - stroke) * 0.5
	center := bounds.Center()

	track := skia.NewPaint()
	track.SetColor(skia.RGB(0x33, 0x33, 0x38))
	track.SetAntiAlias(true)
	track.SetStyle(skia.Stroke)
	track.SetStrokeWidth(stroke)
	canvas.DrawCircle(center, radius, track)

	progress := clamp((g.props.Value-g.props.Min)/(g.props.Max-g.props.Min), 0, 1)

	fill := skia.NewPaint()
	color, ok := parseColor(g.props.Accent)
	if !ok {
		color = skia.RGB(0x3b, 0x82, 0xf6)
	}
	fill.SetColor(color)
	fill.SetAntiAlias(true)
	fill.SetStyle(skia.Stroke)
	fill.SetStrokeWidth(stroke)
	fill.SetStrokeCap(skia.StrokeCapRound)
	canvas.DrawArc(bounds.Inset(stroke/2), -90, progress*360, false, fill)
}

// Marker — Widget interface satisfaction.
var _ ext.Widget = (*GaugeWidget)(nil)

// ── helpers ────────────────────────────────────────────────────────────────
func minF(a, b float32) float32 { if a < b { return a }; return b }

func clamp(n, lo, hi float32) float32 {
	if n < lo { return lo }
	if n > hi { return hi }
	return n
}

func parseColor(spec *string) (skia.Color, bool) {
	if spec == nil || len(*spec) != 7 || (*spec)[0] != '#' {
		return skia.Color{}, false
	}
	parse := func(i int) (uint8, bool) {
		v, err := strconv.ParseUint((*spec)[i:i+2], 16, 8)
		return uint8(v), err == nil
	}
	r, ok1 := parse(1)
	g, ok2 := parse(3)
	b, ok3 := parse(5)
	if !ok1 || !ok2 || !ok3 {
		return skia.Color{}, false
	}
	return skia.RGB(r, g, b), true
}

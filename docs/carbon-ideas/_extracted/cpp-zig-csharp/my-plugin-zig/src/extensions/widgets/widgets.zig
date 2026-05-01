// =============================================================================
// extensions/widgets/widgets.zig — Widgets extension impl.
//
// The `widgets` const lists every widget contributed under this plugin's
// namespace. The engine reads it at comptime to populate the renderer's
// element registry and to emit JSX type augmentations into the host's
// generated TS surface.
// =============================================================================
const nova = @import("nova");
const skia = @import("nova-skia");

// ─── GaugeProps ──────────────────────────────────────────────────────────────
pub const GaugeProps = struct {
    value:  f32,
    min:    f32 = 0.0,
    max:    f32 = 1.0,
    accent: ?[]const u8 = null,   // "#rrggbb"
};

// ─── GaugeWidget ─────────────────────────────────────────────────────────────
pub const GaugeWidget = struct {
    props: GaugeProps,

    pub fn init(props: GaugeProps) GaugeWidget {
        return .{ .props = props };
    }

    pub fn update(self: *GaugeWidget, props: GaugeProps) void {
        self.props = props;
    }

    pub fn layout(_: *const GaugeWidget, c: nova.ext.widget.Constraints) nova.ext.widget.Size {
        const side = @min(c.max.width, c.max.height);
        return .{ .width = side, .height = side };
    }

    pub fn paint(self: *const GaugeWidget, canvas: *skia.Canvas, ctx: *const nova.ext.widget.PaintContext) void {
        const bounds = ctx.bounds();
        const stroke = @min(bounds.width(), bounds.height()) * 0.08;
        const radius = (@min(bounds.width(), bounds.height()) - stroke) * 0.5;
        const center = bounds.center();

        var track = skia.Paint{};
        track.setColor(skia.Color.rgb(0x33, 0x33, 0x38));
        track.setAntiAlias(true);
        track.setStyle(.stroke);
        track.setStrokeWidth(stroke);
        canvas.drawCircle(center, radius, track);

        const progress = std.math.clamp(
            (self.props.value - self.props.min) / (self.props.max - self.props.min),
            0.0, 1.0,
        );

        var fill = skia.Paint{};
        fill.setColor(parseColor(self.props.accent) orelse skia.Color.rgb(0x3b, 0x82, 0xf6));
        fill.setAntiAlias(true);
        fill.setStyle(.stroke);
        fill.setStrokeWidth(stroke);
        fill.setStrokeCap(.round);
        canvas.drawArc(bounds.inset(stroke / 2.0), -90.0, progress * 360.0, false, fill);
    }
};

const std = @import("std");

fn parseColor(spec: ?[]const u8) ?skia.Color {
    const s = spec orelse return null;
    if (s.len != 7 or s[0] != '#') return null;
    const r = std.fmt.parseInt(u8, s[1..3], 16) catch return null;
    const g = std.fmt.parseInt(u8, s[3..5], 16) catch return null;
    const b = std.fmt.parseInt(u8, s[5..7], 16) catch return null;
    return skia.Color.rgb(r, g, b);
}

// ─── declared widgets ────────────────────────────────────────────────────────
pub const widgets = .{
    .{ .tag = "gauge", .impl = GaugeWidget, .props = GaugeProps },
};

// =============================================================================
// Extensions/Widgets/GaugeWidget.cs — circular progress widget.
//
// Widgets inherit `Widget<TProps>` from Nova.Widget. The engine instantiates
// and updates them; widget authors never touch construction lifecycle.
// =============================================================================
using System;
using System.Globalization;
using System.Text.Json.Serialization;

using Nova.Skia;
using Nova.Widget;

namespace MyPlugin.Extensions.Widgets;

public sealed class GaugeProps
{
    [JsonPropertyName("value")]  public required float Value  { get; init; }
    [JsonPropertyName("min")]    public float Min { get; init; } = 0.0f;
    [JsonPropertyName("max")]    public float Max { get; init; } = 1.0f;
    /// <summary>Accent color, "#rrggbb". Defaults to a built-in blue.</summary>
    [JsonPropertyName("accent")] public string? Accent { get; init; }
}

public sealed class GaugeWidget : Widget<GaugeProps>
{
    public override Size Layout(LayoutContext _, Constraints constraints)
    {
        var side = Math.Min(constraints.Max.Width, constraints.Max.Height);
        return new Size(side, side);
    }

    public override void Paint(Canvas canvas, PaintContext ctx)
    {
        var bounds = ctx.Bounds;
        var stroke = Math.Min(bounds.Width, bounds.Height) * 0.08f;
        var radius = (Math.Min(bounds.Width, bounds.Height) - stroke) * 0.5f;
        var center = bounds.Center;

        var track = new Paint
        {
            Color       = Color.Rgb(0x33, 0x33, 0x38),
            AntiAlias   = true,
            Style       = PaintStyle.Stroke,
            StrokeWidth = stroke,
        };
        canvas.DrawCircle(center, radius, track);

        var progress = Math.Clamp(
            (Props.Value - Props.Min) / (Props.Max - Props.Min), 0.0f, 1.0f);

        var fill = new Paint
        {
            Color       = ParseColor(Props.Accent) ?? Color.Rgb(0x3b, 0x82, 0xf6),
            AntiAlias   = true,
            Style       = PaintStyle.Stroke,
            StrokeWidth = stroke,
            StrokeCap   = StrokeCap.Round,
        };
        canvas.DrawArc(bounds.Inset(stroke / 2.0f), -90.0f, progress * 360.0f, false, fill);
    }

    private static Color? ParseColor(string? spec)
    {
        if (spec is null or { Length: not 7 } || spec[0] != '#') return null;
        try
        {
            var r = byte.Parse(spec.AsSpan(1, 2), NumberStyles.HexNumber);
            var g = byte.Parse(spec.AsSpan(3, 2), NumberStyles.HexNumber);
            var b = byte.Parse(spec.AsSpan(5, 2), NumberStyles.HexNumber);
            return Color.Rgb(r, g, b);
        }
        catch (FormatException)
        {
            return null;
        }
    }
}

// =============================================================================
// extensions/widgets/gauge.ts — GaugeWidget implementation.
//
// Widgets extend `Widget<Props>` from @nova/sdk's renderer module. The
// engine instantiates and updates them; widget authors never touch
// new/destroy lifecycle.
// =============================================================================
import {
  Widget,
  type Constraints,
  type LayoutContext,
  type PaintContext,
  type Size,
} from '@nova/sdk/widget';
import { Color, Paint, PaintStyle, StrokeCap, type Canvas } from '@nova/sdk/skia';

export interface GaugeProps {
  value: number;
  min?: number;
  max?: number;
  /** Accent color, `#rrggbb`. Defaults to a built-in blue. */
  accent?: string;
}

export class GaugeWidget extends Widget<GaugeProps> {
  layout(_ctx: LayoutContext, constraints: Constraints): Size {
    const side = Math.min(constraints.max.width, constraints.max.height);
    return { width: side, height: side };
  }

  paint(canvas: Canvas, ctx: PaintContext): void {
    const bounds = ctx.bounds();
    const stroke = Math.min(bounds.width, bounds.height) * 0.08;
    const radius = (Math.min(bounds.width, bounds.height) - stroke) * 0.5;
    const center = bounds.center();

    const track = new Paint();
    track.setColor(Color.rgb(0x33, 0x33, 0x38));
    track.setAntiAlias(true);
    track.setStyle(PaintStyle.Stroke);
    track.setStrokeWidth(stroke);
    canvas.drawCircle(center, radius, track);

    const min = this.props.min ?? 0;
    const max = this.props.max ?? 1;
    const progress = clamp((this.props.value - min) / (max - min), 0, 1);

    const fill = new Paint();
    fill.setColor(parseColor(this.props.accent) ?? Color.rgb(0x3b, 0x82, 0xf6));
    fill.setAntiAlias(true);
    fill.setStyle(PaintStyle.Stroke);
    fill.setStrokeWidth(stroke);
    fill.setStrokeCap(StrokeCap.Round);
    canvas.drawArc(bounds.inset(stroke / 2), -90, progress * 360, false, fill);
  }
}

function clamp(n: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, n));
}

function parseColor(spec: string | undefined): Color | undefined {
  if (!spec || !/^#[0-9a-f]{6}$/i.test(spec)) return undefined;
  return Color.rgb(
    parseInt(spec.slice(1, 3), 16),
    parseInt(spec.slice(3, 5), 16),
    parseInt(spec.slice(5, 7), 16),
  );
}

// Curated Tailwind utility subset → carbon-mini CarbonStyle property bag.
// What's mapped is what carbon-mini's paint pipeline understands today; new
// utilities ship as the runtime grows the prop schema.
//
// Conventions match Tailwind defaults (4px = 1 unit). Colors come from the
// Tailwind v3 default palette (`gray`, `slate`, `red`, `orange`, `amber`,
// `yellow`, `lime`, `green`, `emerald`, `teal`, `cyan`, `sky`, `blue`,
// `indigo`, `violet`, `purple`, `fuchsia`, `pink`, `rose` × 50…900).

export type StyleProps = Record<string, string | number>;

const COLORS: Record<string, Record<string, string>> = {
  white: { DEFAULT: "#ffffff" },
  black: { DEFAULT: "#000000" },
  gray: {
    "50": "#f9fafb", "100": "#f3f4f6", "200": "#e5e7eb", "300": "#d1d5db",
    "400": "#9ca3af", "500": "#6b7280", "600": "#4b5563", "700": "#374151",
    "800": "#1f2937", "900": "#111827", "950": "#030712",
  },
  slate: {
    "50": "#f8fafc", "100": "#f1f5f9", "200": "#e2e8f0", "300": "#cbd5e1",
    "400": "#94a3b8", "500": "#64748b", "600": "#475569", "700": "#334155",
    "800": "#1e293b", "900": "#0f172a",
  },
  red: {
    "100": "#fee2e2", "200": "#fecaca", "300": "#fca5a5", "400": "#f87171",
    "500": "#ef4444", "600": "#dc2626", "700": "#b91c1c",
  },
  orange: {
    "400": "#fb923c", "500": "#f97316", "600": "#ea580c",
  },
  amber: {
    "400": "#fbbf24", "500": "#f59e0b", "600": "#d97706",
  },
  yellow: {
    "400": "#facc15", "500": "#eab308",
  },
  green: {
    "400": "#4ade80", "500": "#22c55e", "600": "#16a34a", "700": "#15803d",
  },
  emerald: {
    "500": "#10b981", "600": "#059669",
  },
  teal: {
    "500": "#14b8a6", "600": "#0d9488",
  },
  cyan: {
    "400": "#22d3ee", "500": "#06b6d4",
  },
  sky: {
    "400": "#38bdf8", "500": "#0ea5e9",
  },
  blue: {
    "100": "#dbeafe", "200": "#bfdbfe", "300": "#93c5fd", "400": "#60a5fa",
    "500": "#3b82f6", "600": "#2563eb", "700": "#1d4ed8", "800": "#1e40af",
  },
  indigo: {
    "400": "#818cf8", "500": "#6366f1", "600": "#4f46e5",
  },
  violet: {
    "400": "#a78bfa", "500": "#8b5cf6", "600": "#7c3aed",
  },
  purple: {
    "400": "#c084fc", "500": "#a855f7", "600": "#9333ea",
  },
  fuchsia: {
    "500": "#d946ef",
  },
  pink: {
    "400": "#f472b6", "500": "#ec4899",
  },
  rose: {
    "500": "#f43f5e",
  },
};

const SPACING_SCALE: Record<string, number> = {
  "0": 0, px: 1, "0.5": 2, "1": 4, "1.5": 6, "2": 8, "2.5": 10, "3": 12,
  "3.5": 14, "4": 16, "5": 20, "6": 24, "7": 28, "8": 32, "9": 36, "10": 40,
  "11": 44, "12": 48, "14": 56, "16": 64, "20": 80, "24": 96, "28": 112,
  "32": 128, "36": 144, "40": 160, "44": 176, "48": 192, "52": 208, "56": 224,
  "60": 240, "64": 256, "72": 288, "80": 320, "96": 384,
};

const FONT_SIZE: Record<string, number> = {
  xs: 12, sm: 14, base: 16, lg: 18, xl: 20, "2xl": 24, "3xl": 30, "4xl": 36,
  "5xl": 48, "6xl": 60, "7xl": 72, "8xl": 96, "9xl": 128,
};

const FONT_WEIGHT: Record<string, number> = {
  thin: 100, extralight: 200, light: 300, normal: 400, medium: 500,
  semibold: 600, bold: 700, extrabold: 800, black: 900,
};

const RADIUS: Record<string, number> = {
  none: 0, sm: 2, DEFAULT: 4, md: 6, lg: 8, xl: 12, "2xl": 16, "3xl": 24,
  full: 9999,
};

function lookupColor(rest: string): string | null {
  // rest like "blue-500" or "white" or "gray-500/50" (we ignore alpha for now)
  const [name, shade] = rest.split("/")[0]!.split("-");
  if (!name) return null;
  const palette = COLORS[name];
  if (!palette) return null;
  const c = shade ? palette[shade] : palette.DEFAULT ?? palette["500"];
  return c ?? null;
}

/** Resolve a single Tailwind class to carbon-mini StyleProps. Returns null
 * if unknown. The compiler concatenates all known classes; unknowns get
 * preserved on the original `class` attribute so the runtime can still see them. */
export function resolveTailwindClass(cls: string): StyleProps | null {
  // Spacing — padding
  if (cls.startsWith("p-")) {
    const v = SPACING_SCALE[cls.slice(2)];
    return v !== undefined ? { padding: v } : null;
  }
  if (cls.startsWith("px-")) {
    const v = SPACING_SCALE[cls.slice(3)];
    return v !== undefined ? { "padding-left": v, "padding-right": v } : null;
  }
  if (cls.startsWith("py-")) {
    const v = SPACING_SCALE[cls.slice(3)];
    return v !== undefined ? { "padding-top": v, "padding-bottom": v } : null;
  }
  if (cls.startsWith("pt-")) {
    const v = SPACING_SCALE[cls.slice(3)];
    return v !== undefined ? { "padding-top": v } : null;
  }
  if (cls.startsWith("pr-")) {
    const v = SPACING_SCALE[cls.slice(3)];
    return v !== undefined ? { "padding-right": v } : null;
  }
  if (cls.startsWith("pb-")) {
    const v = SPACING_SCALE[cls.slice(3)];
    return v !== undefined ? { "padding-bottom": v } : null;
  }
  if (cls.startsWith("pl-")) {
    const v = SPACING_SCALE[cls.slice(3)];
    return v !== undefined ? { "padding-left": v } : null;
  }

  // Spacing — margin
  if (cls.startsWith("m-")) {
    const v = SPACING_SCALE[cls.slice(2)];
    return v !== undefined ? { margin: v } : null;
  }
  if (cls.startsWith("mx-")) {
    const v = SPACING_SCALE[cls.slice(3)];
    return v !== undefined ? { "margin-left": v, "margin-right": v } : null;
  }
  if (cls.startsWith("my-")) {
    const v = SPACING_SCALE[cls.slice(3)];
    return v !== undefined ? { "margin-top": v, "margin-bottom": v } : null;
  }
  if (cls.startsWith("mt-")) {
    const v = SPACING_SCALE[cls.slice(3)];
    return v !== undefined ? { "margin-top": v } : null;
  }
  if (cls.startsWith("mr-")) {
    const v = SPACING_SCALE[cls.slice(3)];
    return v !== undefined ? { "margin-right": v } : null;
  }
  if (cls.startsWith("mb-")) {
    const v = SPACING_SCALE[cls.slice(3)];
    return v !== undefined ? { "margin-bottom": v } : null;
  }
  if (cls.startsWith("ml-")) {
    const v = SPACING_SCALE[cls.slice(3)];
    return v !== undefined ? { "margin-left": v } : null;
  }

  // Gap
  if (cls.startsWith("gap-")) {
    const v = SPACING_SCALE[cls.slice(4)];
    return v !== undefined ? { gap: v } : null;
  }

  // Width / height
  if (cls.startsWith("w-")) {
    const rest = cls.slice(2);
    if (rest === "full") return { width: "100%" };
    if (rest === "screen") return { width: "100%" };
    if (rest === "auto") return { width: "auto" };
    const v = SPACING_SCALE[rest];
    if (v !== undefined) return { width: v };
  }
  if (cls.startsWith("h-")) {
    const rest = cls.slice(2);
    if (rest === "full") return { height: "100%" };
    if (rest === "screen") return { height: "100%" };
    if (rest === "auto") return { height: "auto" };
    const v = SPACING_SCALE[rest];
    if (v !== undefined) return { height: v };
  }

  // Layout
  if (cls === "flex") return { display: "flex" };
  if (cls === "flex-row") return { "flex-direction": "row" };
  if (cls === "flex-col") return { "flex-direction": "column" };
  if (cls === "flex-row-reverse") return { "flex-direction": "row-reverse" };
  if (cls === "flex-col-reverse") return { "flex-direction": "column-reverse" };
  if (cls.startsWith("justify-")) {
    const map: Record<string, string> = {
      start: "flex-start", end: "flex-end", center: "center",
      between: "space-between", around: "space-around", evenly: "space-evenly",
    };
    const v = map[cls.slice(8)];
    return v ? { "justify-content": v } : null;
  }
  if (cls.startsWith("items-")) {
    const map: Record<string, string> = {
      start: "flex-start", end: "flex-end", center: "center",
      stretch: "stretch", baseline: "baseline",
    };
    const v = map[cls.slice(6)];
    return v ? { "align-items": v } : null;
  }
  if (cls === "grow" || cls === "flex-grow") return { "flex-grow": 1 };
  if (cls === "shrink" || cls === "flex-shrink") return { "flex-shrink": 1 };
  if (cls === "grow-0") return { "flex-grow": 0 };
  if (cls === "shrink-0") return { "flex-shrink": 0 };

  // Typography
  if (cls.startsWith("text-")) {
    const rest = cls.slice(5);
    // text-xs / text-sm / text-base / etc.
    if (FONT_SIZE[rest] !== undefined) return { "font-size": FONT_SIZE[rest] };
    // text-{align}
    if (rest === "left" || rest === "center" || rest === "right") {
      return { "text-align": rest };
    }
    // text-{color}
    const c = lookupColor(rest);
    if (c) return { color: c };
  }
  if (cls.startsWith("font-")) {
    const rest = cls.slice(5);
    if (FONT_WEIGHT[rest] !== undefined) return { "font-weight": FONT_WEIGHT[rest] };
  }

  // Backgrounds
  if (cls.startsWith("bg-")) {
    const rest = cls.slice(3);
    const c = lookupColor(rest);
    if (c) return { background: c };
  }

  // Borders / radius
  if (cls === "rounded") return { "border-radius": RADIUS.DEFAULT };
  if (cls.startsWith("rounded-")) {
    const v = RADIUS[cls.slice(8)];
    return v !== undefined ? { "border-radius": v } : null;
  }
  if (cls === "border") return { "border-width": 1 };
  if (cls.startsWith("border-")) {
    const rest = cls.slice(7);
    if (/^\d+$/.test(rest)) return { "border-width": Number(rest) };
    const c = lookupColor(rest);
    if (c) return { "border-color": c };
  }

  // Opacity
  if (cls.startsWith("opacity-")) {
    const n = Number(cls.slice(8));
    if (!Number.isNaN(n)) return { opacity: n / 100 };
  }

  return null;
}

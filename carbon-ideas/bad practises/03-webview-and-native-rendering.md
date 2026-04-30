# 03 — WebView vs Native Rendering

The single architectural lever with the largest effect on the user-visible behaviour of the runtime is the rendering strategy. `findings/01-runtime-optimization.md` §3 and `findings/02-skia-frontend-unified-architecture.md` are the long-form on this. This file is the bad-practise list.

---

## 1. Defaulting to "OS WebView" because Tauri does

Tauri's choice was deliberate and earned: the WebView is what makes the 5–15 MB binary possible. But the cost — three different web engines, three different bug surfaces, three different feature subsets — is documented at length in `production/tauri-reference/08-pain-points.md`.

**Bad:** copy the choice without re-deciding. "Use the OS WebView" is the right default *if* small binary and standard web tech are the priorities. They may not be ours.

**Better:** state the priorities first, then choose.

| Priority ordering | Right default |
|---|---|
| Small binary > pixel consistency | OS WebView |
| Pixel consistency > small binary | Bundled renderer (Skia / Vello / Chromium) |
| Native look-and-feel > both | Native widgets (AppKit / WinUI / GTK) |
| Performance ceiling > everything | wgpu/Vulkan + custom layout (Makepad / Slint) |

Pretending all four are simultaneously achievable is the #1 way to ship none of them.

---

## 2. Three render paths, "auto-detected"

**Bad:** "we use the OS WebView when it's good, fall back to Skia, and have a native renderer for X." Three render paths means three accessibility implementations, three text-input pipelines, three theming stories, three sets of bugs.

**Better:** one default render path. A second is allowed only if it is opt-in, namespaced (different `Window` constructor), and shares no UI code with the first. Don't promise feature parity across them.

---

## 3. Believing "native look" is a feature you can add later

Native look means: the system's button shapes, spacing, focus rings, scrollbar behaviour, dark-mode token cascade, IME placement, accessibility tree, drag-drop affordances, right-click menu styling, and platform-conventional keyboard shortcuts (Cmd+, for prefs on macOS, Alt+F4 on Windows).

**Bad:** ship a webview-rendered UI and add `prefers-color-scheme` CSS, then call it "native."

**Why it fails:** users perceive non-native very fast. Wrong button corner radius, wrong focus outline colour, wrong spacing on macOS context menus — the cumulative impression is "this is an Electron app." Tauri inherits this critique because it usually is webview-rendered.

**Better:** if "feels native" is a real goal, you have three options:

1. **Use platform widgets for chrome** (titlebar, menu, dialogs) and the WebView only for the canvas. macOS users get an `NSWindow`, Windows users get a real WinUI titlebar.
2. **Skia/Vello with platform-aware tokens** — explicitly paint platform-correct buttons and controls. Flutter's `Cupertino*`/`Material*` widgets are this; nobody mistakes Flutter for AppKit, but it is much closer than a webview.
3. **Bypass the UI question** — accept that the app will look like itself, not the OS. Notion, Figma, and VS Code do this and users have stopped caring.

The bad path is option 0: pretend webview = native.

---

## 4. Skipping accessibility because the renderer is a canvas

Skia draws pixels. Pixels do not have a role, label, or focus. Every native renderer eventually has to build a parallel accessibility tree and feed it into the platform's a11y API (`UIAutomation` on Windows, `NSAccessibility` on macOS, `AT-SPI` on Linux, `TalkBack`/`VoiceOver` on mobile).

**Bad:** ship a Skia/Vello UI in v1 with no a11y story. By v2, half the testing effort is retrofitting it.

**Why it fails:** WCAG, EN 301 549, and government procurement (Section 508) all require it. Apps without a11y get pulled from app stores or barred from enterprise buyers. Retrofitting accessibility into a pixel-pushing renderer is one of the hardest engineering tasks in UI.

**Better:**
- Build the accessibility tree alongside the layout tree from day 1.
- Use `accesskit` (Rust crate, plumbs to all three desktop a11y APIs).
- Test with VoiceOver, NVDA, Orca on every release.

The WebView path gets a11y for free (the browser does it). The native path pays for it. Budget accordingly.

---

## 5. Reinventing IME

IME (Input Method Editor — the system that lets users type Chinese, Japanese, Korean, Vietnamese, accented Latin) is one of the most platform-specific subsystems on a desktop OS. WebViews handle it because browsers do. Native renderers must.

**Bad:** "we'll handle Latin input now and add IME later."

**Why it fails:** ~25% of the world's potential desktop users type with an IME. Latin-only is a non-launch in CJK markets. IME handling involves composing windows, candidate menus, surrogate pair handling, dead keys, and per-OS IPC with the input manager.

**Better:**
- Decide IME-first. Reference Flutter's `TextInputPlugin`, Slint's `TextInput`, or Chromium's `RenderWidgetHostViewBase`.
- Test in Pinyin, Wubi, IBus, MacIM, Microsoft IME on every PR that touches text.
- Don't ship a "preview" without it, even to internal users.

---

## 6. Forgetting DPI / mixed-DPI

A laptop with a 200% scale plus an external 100% monitor is normal. The window straddling both is normal. Re-laying-out on every DPI change must be free of jank.

**Bad:** sample DPI once at window creation. Cache layout in physical pixels. The user drags to the second monitor and the UI is half-size.

**Better:**
- Layout always in logical pixels (`dp`/`pt`).
- DPI is a per-monitor property; a window can be on two monitors at once and Windows tells you which has more area.
- Re-paint on `WM_DPICHANGED` (Windows), `windowDidChangeBackingProperties:` (macOS), `gdk_monitor_get_scale_factor` change (GTK).
- Test on a 1.0/2.0/2.5/1.5 scale matrix.

---

## 7. Not handling the "compositor lost the GPU" case

WebKitGTK silently falls back to software rendering on Wayland + NVIDIA + DMABUF (the workaround in `08-pain-points.md` is hard-coded env vars). WebView2 has its own GPU-process recovery flow. Native wgpu/Vulkan apps must handle device loss explicitly.

**Bad:** assume the GPU stays. Crash on `VK_ERROR_DEVICE_LOST` or paint black on driver crash.

**Better:**
- Detect device loss; recreate the swapchain.
- Fall back to a software path (Skia software, Vello CPU) for "renders correctly but slow" mode.
- Test by disabling the GPU mid-run (DDU on Windows, `kextunload` on macOS, `xrandr --off` on Linux).

---

## 8. Believing one renderer is enough for "embed in a browser tab"

A non-trivial number of desktop apps eventually want a web build (Figma, Penpot, Linear). If the runtime is built on Skia/Vello, the web build needs Skia-on-WebGL or Vello-on-WebGPU, which is a second rasterizer with subtly different glyph rendering, gradient interpolation, and AA behaviour.

**Bad:** ship the desktop renderer, claim "you can also build for web," and discover six months later that text rendering on web does not match desktop.

**Better:** decide up front:
- "Desktop only, no web target" — one renderer, simple.
- "Desktop + web, pixel parity required" — Skia (CanvasKit-WebGL) or Flutter Web are the existence proofs. Both have caveats; both are big.
- "Desktop + web, parity not required" — two renderers, document the differences, test both.

---

## 9. The "we'll write our own layout engine" trap

Flexbox + grid + absolute is a 30-year-old design with hundreds of person-years of bug fixing. Every Rust GUI framework that has tried to write a new one has either reimplemented flexbox (taffy, the existence proof we should reuse) or shipped a worse one (Slint's earlier custom layout, which they have since improved).

**Bad:** "let's design a better layout engine."

**Better:** use `taffy` (or its successor). It implements flexbox, grid, and block layout in pure Rust, is well-tested against the WPT layout tests, and is the layout engine in Bevy, Dioxus Blitz, and others. The differentiation is *what* you let users express, not *how* you compute layout.

---

## 10. Ignoring text shaping

Drawing English text is `CanvasRenderingContext2D.fillText`. Drawing Arabic, Hindi, Thai, or even basic ligatures requires shaping (via HarfBuzz), bidi (via ICU), and a font fallback chain. Browsers do this for you; native renderers do not.

**Bad:** plug in `rusttype` and call it done.

**Better:**
- HarfBuzz via `rustybuzz` for shaping.
- ICU4X (`unicode-bidi`) for bidi.
- A font fallback list per script, with a fast lookup (e.g. ICU `udata`).
- Test with: `🇫🇷 مرحبا नमस्ते こんにちは Здравствуйте 안녕하세요 ﷺ` in one paragraph.

If the runtime is built on a WebView, this is free. If not, it is one of the larger engineering items.

---

## 11. Pretending the WebView is sandboxed

WebView2 and WKWebView are real sandboxes from the OS process model. WebKitGTK is *less* of one — its sandbox depends on `bwrap` being available and configured. Plus, anything you expose via IPC is by definition outside the sandbox.

**Bad:** assume "the renderer is sandboxed, so XSS can't escape." Tauri-style runtimes have a wide-open IPC surface to native code; an XSS that can call any allowed `invoke` is sandbox escape territory.

**Better:** treat the renderer as a security boundary that is one IPC call away from being defeated. The capability system (covered in `07-security-bad-practices.md`) is the actual sandbox.

---

## 12. Underestimating the cost of leaving the WebView

To leave the WebView, you sign up for: layout, paint, text shaping, bidi, IME, a11y, font fallback, image decode (PNG/JPEG/AVIF/HEIC), video decode (libdav1d, hardware H.264), animation timing, scroll inertia, drag-drop, clipboard, drag-region semantics, undo stack, focus tree, tab order, keyboard navigation, system theme bridging, high-contrast mode, RTL mirroring, pointer events vs touch events, hover/focus styling, link semantics for screen readers.

Every one of these is a 1–10 person-week project on its own. The total budget for a "native renderer" runtime that matches the WebView's coverage is multiple person-years.

**Bad:** assume "Skia is just a drawing library, the rest is easy."

**Better:** pick the smallest renderer-replaceable surface that delivers the goal. If the goal is "60 fps animation in a single canvas," embed a `wgpu` surface inside an otherwise webview-driven app. If the goal is "no webview at all," budget multi-year and look at Slint / Iced / Dioxus + Blitz first to inherit work already done.

---

## Summary

WebView is the easy default and a real cost. Native rendering is the right answer for some products and an enormous engineering bill for the rest. The bad practise is choosing without measuring; the worst is choosing twice and shipping both.

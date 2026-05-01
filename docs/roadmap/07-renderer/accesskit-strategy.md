# Choice: AccessKit in the kernel, AccessKit as required plugin, or AccessKit deferred?

This is a CHOICE file. It does not pre-decide. It lays out the three real options for how carbon-native integrates accessibility, what each one costs, what each one buys, and what comparable projects have done. When you've decided, tell me which option, and I'll write the consequences into the rest of the renderer epic, into `04-security-and-capabilities/`, into the stdlib epic (`11-stdlib/`), and wherever else the choice affects.

The decision is harder than it looks because the cheapest option (defer) is essentially closed by external constraints — enterprise procurement, EN 301 549 compliance, Section 508 in the United States, equivalent regulations in the EU and Canada, and the operational reality that retrofitting accessibility into a pixel-pushing renderer is one of the hardest engineering tasks in UI. So the choice in practice is between two flavors of "include it" — kernel or plugin — with "defer" included for completeness because someone reading this should understand why we're not entertaining it seriously.

## Background: what AccessKit is and what it does

AccessKit is a Rust crate maintained by Matt Campbell (formerly of NV Access, the NVDA screen-reader project). It provides a single Rust API for declaring an accessibility tree — a parallel structure to the visual UI, populated with roles ("button," "checkbox," "list item"), names ("Submit," "Enable notifications"), values, states, and bounds — and plumbs that tree to each desktop OS's native accessibility API.

On Windows, AccessKit talks to UI Automation (UIA), which is what Narrator, NVDA, JAWS, and ZoomText consume. On macOS, AccessKit talks to NSAccessibility, which is what VoiceOver and Switch Control consume. On Linux, AccessKit talks to AT-SPI (the bus protocol used by Orca and the GNOME accessibility stack). The crates that provide the platform glue — `accesskit_winit`, `accesskit_macos`, `accesskit_unix` — are separate companions to the core `accesskit` crate.

The compelling thing about AccessKit, from our point of view, is that it's a single API. We declare the tree once; the platform glue handles the three OS-specific flavors. Without AccessKit, accessibility integration is three separate codebases, three separate sets of bugs, three separate testing matrices. With AccessKit, it's one codebase that the AccessKit team maintains.

The compelling thing from a maintenance point of view: AccessKit is used by Bevy, by egui, by Slint, by Iced (recent versions), by xilem, by parts of the Linebender stack. We'd be on a well-trafficked path; the bugs that affect us would also affect those projects, which means they'd be more likely to get fixed by people who aren't us.

Binary cost: roughly 150–300 KB depending on which platform glue we include and how the LTO pass treats it. The 150 KB end of the range is a single-platform build with aggressive feature gating; the 300 KB end is all three platforms with full feature surface. Most projects land near the middle.

Engineering cost to integrate from scratch: roughly 2–4 weeks for the initial wiring (the accessibility tree gets built alongside the layout tree, the AccessKit nodes get populated, the platform glue gets initialized). Then ongoing per-component cost — every stdlib component (`Button`, `TextInput`, `Checkbox`, `Tab`, `Combobox`, `List`) needs its `aria_role()`-equivalent declarations correct.

## Why "defer" is not really an option

Before laying out the two real options, let's be explicit about why "ship v1 without AccessKit and add it in v1.x" is functionally closed.

**Enterprise procurement requires it.** If we want carbon-native to be the framework someone picks for an internal enterprise tool — which is one of the explicit positioning targets — accessibility is a procurement-blocker. United States federal agencies cannot purchase software that fails Section 508 compliance. EU public-sector procurement applies EN 301 549 (which is broader than Section 508). Most Fortune-500 companies have internal procurement standards that require WCAG 2.1 AA conformance for software they purchase. A carbon-native app that doesn't expose an a11y tree fails all of these on inspection.

**App-store policies require it on at least one platform.** Mac App Store has accessibility requirements. Microsoft Store has them. The web app stores (PWA-flavored distribution) have them. Even side-loading distribution channels increasingly check.

**Retrofitting is genuinely hard.** Every framework that has done this — Slint, early egui, early Druid — describes the retrofit as multi-engineer-month work that produces a worse result than building it in. The reason is structural: the accessibility tree has to mirror the visual tree, but the visual tree's shape is dictated by reactivity, layout, and the component implementer's choices about subtree composition. Retrofitting a11y means going through every existing component and figuring out what its a11y shape should be, after the fact, often by someone who didn't write the component. The work is large and the bugs are subtle.

**Users with disabilities are real users.** Roughly 15% of the global population has some form of disability. A meaningful subset uses assistive technology. A framework that doesn't support them is unshipple as a "general-purpose" tool, even if no formal regulation cared.

The framing-level commitment in `00-the-frame/the-current-state.md` puts AccessKit on the v1.0 ship list. The triage synthesis (`_archive/00-triage-synthesis.md§Net priority commitments A11Y-1`) also puts it as a P0 commitment. So the real question is not "do we ship a11y in v1," it's "where does it live."

## Option A: AccessKit in the kernel

AccessKit is statically linked into `carbon-mini.exe`. Every app, by virtue of running on carbon-native, has the accessibility tree built, populated, and exposed to the OS automatically. There is no opt-in; there is no configuration; the app developer can't accidentally ship a non-accessible app because accessibility is on by default for every component.

**What it buys:**

Default-on accessibility. The most important property we can give. App authors who don't think about accessibility (most app authors most of the time) ship accessible apps anyway, because the framework does it for them. This is how the web works — `<button>` is accessible whether or not the developer thinks about it; a `<div role="button">` that someone hand-rolled is the failure mode. Putting AccessKit in the kernel makes carbon-native's default closer to the web's `<button>` than to the hand-rolled `<div>`.

Stdlib integration is direct. The kernel ships the stdlib component definitions; if AccessKit is in the kernel, the components can use it directly without any plugin handshake. `Button` has its `aria_role` set to "button," `TextInput` has its role set to "textbox," and so on. No coordination across a plugin boundary.

The accessibility tree is consistent across apps. Every carbon-native app exposes the same tree shape; screen readers learn one set of patterns; user expectations are stable.

The build pipeline is simpler. No special handling for "the a11y plugin needs to be loaded before any UI is rendered."

**What it costs:**

Binary size. 150–300 KB, depending on which platforms and which features. Against a 1.5 MB target, this is 10–20% of budget for a single subsystem. After wgpu/audio/image extraction (the realistic post-extraction kernel is ~1.7 MB, per `02-binary-size-and-cold-start/README.md`), AccessKit pushes us to ~2.0 MB. That's a meaningful chunk of the v1 stretch goal.

It's not extractable. Once it's in the kernel, it's in. We can't tell apps "you don't need a11y, we'll save you the binary cost" — most apps, even ones the developer thinks don't need a11y, do.

The kernel grows in a way that contradicts the "kernel is everything-only-everyone-needs" framing. The framing in `00-the-frame/what-we-are.md` says the kernel contains "window management, the event loop, the layout engine (Taffy), the text rasterizer (fontdue), the CPU rasterizer (tiny-skia), the JS engine (rquickjs/QuickJS), the bundle loader, and a plugin loader. That is all." AccessKit is not on that list. Adding it requires either expanding the list or accepting the kernel-grows-by-exception pattern.

**What comparable projects do:**

**egui** ships AccessKit integration in its core; not optional. egui is 1.5+ MB total binary in typical configurations.

**Slint** ships native a11y integration (UIA on Windows, NSAccessibility on macOS, AT-SPI on Linux). Slint's binary is around 1 MB in its smallest configuration; the a11y integration is part of that.

**Iced** has AccessKit integration in recent versions, in core. Iced is 5+ MB; the a11y cost is buried in the larger binary.

**Bevy** uses AccessKit for its UI subsystem. Bevy is much larger than us; the a11y cost is rounding error.

The pattern: every UI framework that takes accessibility seriously has it in the core. None has done the "a11y plugin" pattern carbon-native is considering. We'd be unique in attempting Option B.

## Option B: AccessKit as required plugin (`carbon-a11y`)

AccessKit lives in a plugin called `carbon-a11y`. Every app's `carbon.toml` is required to declare `[plugins.carbon-a11y]`. The CLI's `carbon doctor` and `carbon build` enforce this — an app that hasn't declared it fails to build or fails to publish. The kernel knows about an "accessibility-tree-provider" interface; the plugin provides it; the kernel calls into the plugin to populate the tree on every relevant scene-graph change.

This is the "everything that can be a plugin should be a plugin" interpretation taken to its conclusion: accessibility is large enough to be a plugin, so it is a plugin, but it's also too important to be optional, so it's a *required* plugin enforced by tooling.

**What it buys:**

Binary discipline preserved. The kernel stays under 1.7 MB; AccessKit's 150–300 KB lives in the plugin, which the app ships separately. The "kernel is everything-only-everyone-needs" framing stays intact.

Plugin upgrade independence. AccessKit can ship updates as a plugin release without requiring a kernel release. If AccessKit upstream releases a fix for an NSAccessibility bug, we ship a new `carbon-a11y` plugin version; existing apps update their plugin lockfile and pick it up. Without recompiling the kernel.

Per-platform plugin variants. Following the same pattern as `carbon-canvas` per `extract-wgpu.md`: ship `carbon-a11y/windows-x86_64.dll` with only the UIA glue, `carbon-a11y/macos-aarch64.dylib` with only the NSAccessibility glue, `carbon-a11y/linux-x86_64.so` with only the AT-SPI glue. Each per-platform variant is smaller than the universal binary.

Future flexibility. If AccessKit ever has a competitor we want to switch to, we swap the plugin's implementation without touching the kernel.

**What it costs:**

The "required plugin" pattern is a wart. Every app's `carbon.toml` repeats `[plugins.carbon-a11y]`. The `carbon create` template includes it. The `carbon doctor` warning for "you removed it, did you mean to?" exists. The plugin lockfile reports it. The `carbon publish` checks it. None of these are individually large costs, but they're collectively friction. Apps that wanted to ship a deliberately-non-accessible app (a game, an art piece, a demo) can't do so without bypassing the check, which means we either let them or we don't, and either way the story is messy.

Plugin loading overhead. Loading a plugin at startup is a few milliseconds. For a plugin that every app loads, this is in the cold-start budget. Plausibly small enough not to matter; not zero.

The accessibility tree has to cross a plugin boundary on every scene-graph mutation. Today plugin calls are cheap (in-process function calls through the v-table) but they're not as cheap as a direct call. If the a11y tree updates 100 times per frame, the per-frame plugin-call overhead is real. The mitigation: batch a11y updates, only flush at frame boundaries. Standard pattern; should work.

The stdlib components have to call into the plugin to declare their a11y properties. Today the stdlib lives in the kernel (or wherever `11-stdlib/` lands). With AccessKit in a plugin, the stdlib component for `Button` calls into the `carbon-a11y` plugin to register itself; the registration crosses a plugin boundary. This is solvable but adds plumbing.

The "accessibility is on by default" property is harder to enforce. With Option A, AccessKit is just there; with Option B, the kernel has to refuse to render unless `carbon-a11y` is loaded, or it has to render-anyway-but-tell-the-developer. Either choice is awkward.

**What comparable projects do:**

We'd be the only major UI framework to do this. The "a11y is a required plugin" pattern doesn't exist elsewhere. Most projects keep it in the core because the integration is too tight for a plugin boundary to fit cleanly.

That doesn't mean we shouldn't do it — being unique in design is fine if the design is right. But it does mean we don't have a roadmap from anyone else's experience.

## Option C: defer AccessKit to v1.x or v2

AccessKit is not in v1.0. The kernel ships without it. The v1.x or v2 release wires it in.

**What it buys:**

Smaller v1.0 kernel (saves the 150–300 KB).

Less v1.0 engineering scope (saves 2–4 weeks plus per-component a11y declarations across the stdlib).

**What it costs:**

Everything in the "Why 'defer' is not really an option" section above. Enterprise procurement is closed. App-store policies are violated. The retrofit is multi-engineer-month work that produces a worse result than building it in.

Worse: shipping v1.0 without a11y means shipping v1.0 with a public reputation as "carbon-native is the framework that doesn't care about accessibility." That reputation is hard to undo. Even if v1.x wires it in, the framing "they bolted it on after the fact" sticks.

**What comparable projects do:**

Slint shipped early versions without complete a11y, regretted it, retrofitted, and now considers a11y a P0 forever. Druid shipped without it, plans never to. Iced added it in 2024; the lead acknowledged the retrofit was significantly harder than they expected. Every framework that has tried this has come back with the same conclusion: don't.

This option is included for completeness. It's not a recommendation. It's the option you pick if you think enterprise / app-store / regulatory considerations are dramatically wrong — which they aren't.

## Decision matrix

| Dimension | A: in kernel | B: required plugin | C: defer |
|---|---|---|---|
| Kernel binary cost | +150–300 KB | 0 | 0 |
| App-side binary cost | 0 | +150–300 KB | 0 |
| Default-on accessibility | yes | yes-with-friction | no |
| Plugin lockfile clutter | none | every app declares | none |
| Engineering effort v1.0 | ~3 weeks integration + per-component | ~5 weeks integration + plugin glue + per-component | 0 v1.0; ~10 weeks retrofit later |
| Enterprise procurement story | strong | strong | unshippable |
| Plugin upgrade independence | no | yes | n/a |
| Aligns with "kernel is everything-only-everyone-needs" framing | weak (a11y not on the canonical list) | strong | weak (broken regardless) |
| Risk of bugs from kernel/plugin boundary | none | low-medium | n/a |
| Precedent in other frameworks | many (egui, Slint, Iced, Bevy) | none | several, all regretted |

## What the question really is

Strip away the noise: the question is whether the binary-size cost is worth keeping the kernel framing pure.

If you think the 1.5 MB framing is the most load-bearing constraint and breaking it for any subsystem opens the door to breaking it for others (storage, networking, devtools, etc.), Option B preserves the discipline. The cost is the "every app declares carbon-a11y" wart, which is tolerable but ugly.

If you think the 1.5 MB framing already has to flex (the realistic post-extraction number is ~1.7 MB anyway, and the kernel has to grow to accommodate text shaping, which is multi-MB), then adding 150–300 KB of AccessKit on top doesn't meaningfully change the story. Option A buys default-on accessibility with no friction.

If you think v1.0's velocity is the most important constraint and accessibility can be added in v1.x, Option C — but as discussed, this is a position the rest of the roadmap has effectively closed.

## Recommendation, since you'll ask

You said don't pre-decide, and I won't. But I'll flag where I'd lean if asked: Option A. The "every app declares `carbon-a11y`" wart in Option B is small but persistent; every newcomer to carbon-native runs into it; every template includes it; every doc has to explain it. The kernel framing is already going to flex slightly to fit text shaping, glyph caches, and bundled fonts; adding AccessKit on top is in the noise. The "default-on" property is the load-bearing one — most app authors will never think about a11y, and the framework should make their apps accessible without their thinking about it. Option A is the path that delivers that.

But the call is yours. The trade-offs are real and Option B has its merits, particularly if the "kernel discipline is everything" framing is something you want to enforce strictly.

When you've decided, tell me which option, and I'll:

- Update `00-the-frame/what-we-are.md` to either include AccessKit in the kernel's enumerated contents (Option A), or to clarify that `carbon-a11y` is the one always-required plugin (Option B).
- Add the consequences to `11-stdlib/` (the per-component a11y story).
- Wire in to `04-security-and-capabilities/` (a11y has capability questions: who can read the a11y tree? Screen-readers from the OS, not arbitrary code).
- Add the budget impact to `02-binary-size-and-cold-start/README.md`.

## Open sub-questions, downstream of this

Whatever you pick, these need answers:

1. **Per-component a11y declaration shape.** Each stdlib component (Button, TextInput, Checkbox, RadioGroup, Tabs, Combobox, List, Tree, Dialog, Tooltip, Toast, Menu, Toolbar, etc.) needs an a11y role and a way to expose its name, value, and state. How is this expressed in the JSX? `<Button aria-label="Submit">`? `<Button accessibleName="Submit">`? `<Button aria-label={t("submit")}>`? This is a stdlib design question and lives there once the choice above is made.

2. **Screen reader testing matrix.** NVDA on Windows is ubiquitous; VoiceOver on macOS is built-in; Orca on Linux is the major option. Do we test on all three on every release? Probably yes, manually. CI doesn't realistically run screen readers; manual checklist is the answer.

3. **Keyboard navigation.** A11y is more than the tree; it's also tab order, focus rings, keyboard shortcuts. The stdlib has to be keyboard-navigable. Cross-references to `11-stdlib/keyboard-navigation.md` or wherever that lands.

4. **High-contrast mode.** Windows and macOS both have high-contrast accessibility settings. Do our themes respect them? Probably yes via system-color tokens in `06-dsl/` or the styling story.

5. **Reduced-motion mode.** OS preference for "respect prefers-reduced-motion." Animations should respect it. Cross-cutting; lives in animation infrastructure.

6. **Live regions for screen readers.** ARIA live regions ("politely" announce updates; "assertive" interrupt). Do we expose this? Probably yes; how is the question.

These can wait until the kernel-vs-plugin choice is made.

# 01 — Architecture Anti-Patterns

The structural decisions you regret are the ones you can't refactor out without a rewrite. These are the ones to avoid up front.

---

## 1. Cloning Tauri's shape and calling it differentiation

**Bad:** "Tauri but in language X" or "Tauri with feature Y bolted on." If the runtime is still WebView + Rust + JSON IPC, it inherits every constraint already documented in `production/tauri-reference/08-pain-points.md`: WebView fragmentation, IPC serialization wall, capability sprawl, mobile plugin gap.

**Why it fails:** the differentiating axes that actually matter — startup, memory floor, render consistency — are dictated by the WebView, not by the host language. Swapping Rust for Go (Wails) or for C++ (Sciter) does not move those numbers.

**Better:** pick one architectural axis and commit to it. The candidates worth committing to are listed in `08-improvements-over-tauri.md`. "Smaller IPC surface," "Skia-by-default," and "hermetic cross-build" are all defensible. "Tauri but cleaner" is not.

---

## 2. One process or all-the-processes — without choosing on purpose

Electron uses a multi-process model (one renderer per window, plus GPU + utility). Tauri uses a single-process model (one webview per window, but all in-process via WRY). Each has knock-on effects.

**Bad:** start single-process for "simplicity," then add `Worker` plugins, sidecars, and external helper executables until you have a process tree without a process model. You end up with the cost of multiprocess (IPC, lifecycle bugs, zombie processes on crash) without the isolation benefit.

**Why it fails:** crash isolation, GPU sandboxing, and per-tab memory accounting all need a documented multi-process boundary. Bolting it on later means every plugin author has to learn the new boundary, and the v1 plugins won't be safe across it.

**Better:** decide v0:
- **Single-process, single-webview** — match Tauri. Cheap, fine for tools, tray apps, single-window.
- **Single-process, multi-webview** — Tauri's default. Fine until one webview hangs and freezes the app.
- **Host + render workers** — Chrome-style. Expensive but the only safe answer if you ship a browser-like product or run untrusted plugins.

Document the choice in the architecture doc; gate plugin APIs on it.

---

## 3. Letting "plugins" mean five different things

Tauri's plugin surface is overloaded: "plugin" can mean a Rust crate, a JS API surface, a mobile native module (Swift/Kotlin), and an ACL permission bundle, all at once. The result is friction documented in `production/tauri-reference/06-plugins-and-ipc.md`.

**Bad:** copy the pattern verbatim and call all of them "plugins." Now `plugin add` could do five different things and the user has to read the source to know which.

**Better:** name the layers and keep them separable.

| Concept | Purpose | Trust model |
|---|---|---|
| **Module** | Host-internal Rust crate registered with the builder | Full host trust |
| **Capability** | Permission bundle the app declares it needs | Reviewed at build time |
| **Extension** | User-installed code, sandboxed (WASM component) | Untrusted, capability-gated |
| **Native binding** | Per-OS Swift/Kotlin/C glue called via FFI | Full host trust, audited |

Four nouns, four lifecycles. A user installing a Figma-style extension is in a totally different trust regime than a developer adding `tauri-plugin-fs`; conflating them is how supply chain compromises get easy.

---

## 4. Premature plugin store

**Bad:** ship a centralised registry, namespacing rules, semver policy, and a "publish" CLI before three internal modules use the same plugin shape.

**Why it fails:** the plugin API becomes an ABI before the first version of it is right. Every breaking change to the runtime is now an ecosystem migration problem.

**Better:** internal modules only for v1. Mark the plugin API `#[doc(hidden)]` or its language equivalent. Promote to public when the same shape has survived 6+ months of internal use unchanged.

---

## 5. Conflating "the app" with "the runtime"

Tauri does this well — `tauri::Builder` is a library, not a daemon. Some clones get it wrong by shipping the runtime as a separately-running service that apps register with.

**Bad:** a long-running "runtime daemon" the app talks to over a socket. This re-creates the multi-process fragility without the multi-process isolation.

**Better:** the runtime is a library. Each app is a single self-contained binary that links it. Updates ship as new app binaries (or A/B partitions on mobile), not as runtime daemon upgrades that affect every installed app.

---

## 6. Mixing "framework concerns" into the app shell

A WebView host should do four things: spawn the OS webview, route IPC, expose system APIs through capabilities, and hand the lifecycle to the OS event loop. Anything else — a router, a state container, an opinionated UI library — belongs in user-space.

**Bad:** ship a "blessed" frontend framework and a "blessed" router as part of the runtime. Now the runtime version pins user code.

**Better:** the runtime is framework-agnostic. Provide adapters (React, Solid, Svelte, vanilla) as thin separate packages. Tauri got this right; Electron-Forge / Quasar / NW.js variously got it wrong.

---

## 7. Layer skipping

A clean layered runtime looks like this (mirrors `findings/02-skia-frontend-unified-architecture.md`):

```
App        → declarative components
Reactivity → diff or signals
Layout     → flexbox/constraints
Style      → cascade or tokens
Paint      → display list
Renderer   → Skia / wgpu / WebView
GPU        → Metal / Vulkan / D3D12
Surface    → winit / NSView / X11
```

**Bad:** let the App layer reach down to the GPU layer for "just one optimization." This is how you get a UI library that only works on the renderer it was prototyped on.

**Why it fails:** the renderer is the layer most likely to change (Skia → Impeller for Flutter, software → wgpu for Slint, WebView → native for us). Every leak through the abstraction is a place future-you cannot move.

**Better:** mechanical layering with a stable Paint API (display list with a documented op set). The renderer is replaceable; the App never knows.

---

## 8. Treating mobile as a config flag

Tauri 2 ships mobile as a target. The pain points doc captures that the desktop ↔ mobile gap is much wider than `tauri build --target ios` suggests: lifecycle, push, background, deep linking, in-app purchases, store review — all distinct.

**Bad:** market "one codebase for desktop and mobile" while shipping a desktop-first runtime where mobile is a bolt-on with a different plugin surface.

**Better:** if mobile is a goal, it goes in v1's design (event loop, lifecycle states, file paths, rendering pipeline) — not v3's roadmap. If mobile is not a goal, say so. "Desktop only, by design" is a stronger story than "mobile is coming."

---

## 9. Designing for hot reload that doesn't survive contact with native

Web dev expectations: edit a TS file, see the change in <500 ms with state preserved. Real native code (Rust, Swift, Kotlin) does not hot-reload — Rust compile times are seconds to minutes, native module reloads need linker work, and Swift bridges need `dlopen`-style tricks.

**Bad:** promise "hot reload everywhere." Users discover only frontend reloads work, native changes need a full rebuild, and the `setup` closure does not re-run.

**Better:** scope the promise. Frontend = HMR via Vite. Rust = `cargo watch` rebuild + restart. Native = full rebuild. Document it. Building Rust hot-reload is a research project, not a runtime feature.

---

## 10. Inventing a new manifest format

`tauri.conf.json` (with JSON5/TOML support) is a chunky schema, but it is one place. Some clones split into 4–6 config files and call it "modular."

**Bad:** `app.toml` + `bundle.toml` + `signing.toml` + `capabilities/*.toml` + `updater.json` + `plugins/*.json` and a CLI that has to read all of them to render `tauri info`.

**Why it fails:** humans need one file to grep. Tooling needs one schema to validate. CI needs one path to cache.

**Better:** one root config (`app.toml` is fine). Capabilities can live in `capabilities/` because they are per-window — a real reason to split. Splitting because "config files should be small" is not.

---

## 11. Letting the CLI grow new verbs every release

`tauri` already has `dev`, `build`, `info`, `migrate`, `add`, `plugin`, `permission`, `signer`, `bundle`, `inspect`, `android`, `ios`. Each one is a documentation surface and a CI integration.

**Bad:** keep adding verbs. By v3, no one knows the difference between `app new`, `app create`, and `app init`.

**Better:** every new verb has to delete a flag from somewhere else. CLI surface area is a budget, not a free dimension.

---

## 12. No story for headless / CI / tests

If there is no documented way to run the app without a display, every CI test that touches the UI is going to be flaky.

**Bad:** assume Xvfb on Linux, `windowsTerminal` on Windows, and "macOS hosts have a display anyway."

**Better:** ship a `headless` mode in the runtime: paint to an offscreen surface, route IPC through stdin/stdout, expose a deterministic event injection API. Playwright / Detox-style automation hooks get built once, not reinvented per app.

---

## 13. Ignoring the "second window" problem

Most Tauri apps start with one window and grow. The second window reveals every assumption baked into globals: which window owns the menu bar, which receives drops, which is the "main" for `app.exit()`, which gets the deep link on `open-url`.

**Bad:** treat windows as a list with an implicit `[0]` for "main."

**Better:** every window has an ID from the start. Every API that "operates on the main window" is explicit about which window. The single-window app is just the special case.

---

## Summary

The architecture mistakes worth avoiding are mostly about **identity and boundaries**: what is a process, a plugin, a window, a config file. Get the nouns right; the verbs follow. Get them wrong and v2 is a rewrite.

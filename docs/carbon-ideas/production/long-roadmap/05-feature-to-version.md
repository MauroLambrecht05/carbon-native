# Feature-to-Version Map

This table maps every meaningful feature mentioned across the existing dossiers
(`production/runtime-v1/`, `production/ecosystem/`, `production/roadmap/`,
`production/v2/`, `production/tauri-reference/`) to the Carbon version that delivers it.
Features are grouped by pillar.

When a feature appears multiple times in the source dossiers, this map records its
*delivery* version — typically the first minor that ships it as production-ready.

## CLI

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| `carbon new` scaffold                         | v1.0      |
| `carbon dev` hot-reload                       | v1.0      |
| `carbon build` (mac/win/linux baseline)       | v1.0      |
| `carbon sign` (notarize/Authenticode/GPG)     | v1.0      |
| `carbon publish` to update channel            | v1.0      |
| `carbon doctor`                               | v1.1      |
| `carbon why <pkg>`                            | v1.1      |
| `carbon build --replay`                       | v1.1      |
| `carbon plugin new`                           | v1.3      |
| `carbon plugin install`                       | v2.4      |
| `carbon build --target web`                   | v3.0      |
| `carbon build --target ios`                   | v3.1      |
| `carbon publish --target ios`                 | v3.1      |
| `carbon audit`                                | v2.1      |
| `carbon replay <bundle>`                      | v4.4      |
| Workspace mode                                | v2.0      |
| Profile-guided builds                         | v2.0      |
| Plugin lockfiles                              | v1.3      |

## Build & bundling

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| macOS .app/.dmg                               | v1.0      |
| Windows .exe/.msi                             | v1.0      |
| Linux .AppImage/.deb                          | v1.0      |
| macOS .pkg                                    | v1.2      |
| Windows MSIX                                  | v1.2      |
| Linux Flatpak/Snap                            | v1.2      |
| Universal macOS binary                        | v1.2      |
| Windows ARM64                                 | v1.2      |
| Delta updates                                 | v1.2      |
| Update channels (stable/beta/nightly)         | v1.2      |
| Bundler plugin API                            | v1.2      |
| Web bundle target                             | v3.0      |
| iOS .ipa target                               | v3.1      |
| Android target (prototype)                    | v3.2      |
| MDM-aware install bundles                     | v3.4      |
| SBOM emission                                 | v3.4      |
| SLSA L3 attestations                          | v3.4      |

## Runtime

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| Skia + winit window/event loop                | v1.0      |
| IPC v1 (locked wire format)                   | v1.0      |
| Capability enforcement                        | v1.0      |
| Auto-updater (full image)                     | v1.0      |
| AOT JS compiler                               | v2.0      |
| IPC batching                                  | v2.0      |
| Frame-aligned scheduler                       | v2.0      |
| IPC zero-copy binary                          | v2.0      |
| Skia surface caching                          | v2.0      |
| Sandbox v2 + capability forwarding            | v2.1      |
| Per-window capability scoping                 | v2.1      |
| Capability audit log                          | v2.1      |
| Web renderer (canvas/WebGL)                   | v3.0      |
| Server-side first paint (web)                 | v3.0      |
| iOS production runtime                        | v3.1      |
| Android prototype runtime                     | v3.2      |
| Native compositor coexistence                 | v3.2      |
| Distributed plugin transport (TCP+TLS)        | v3.3      |
| mDNS plugin discovery                         | v3.3      |
| Capability projection across machines         | v3.3      |
| Plugin worker pool                            | v3.3      |
| Deterministic time + scheduler                | v4.4      |

## Framework (Char)

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| Char primitives + Solid-compat shim           | v1.0      |
| Suspense, error boundaries                    | v1.0      |
| Layout-aware reactivity                       | v2.0      |
| Drop Solid-compat shim                        | v2.3      |
| Async transitions                             | v2.3      |
| Server functions (`"use server"`)             | v2.3      |
| Macro system                                  | v2.3      |
| Type-driven props                             | v2.3      |
| Char migration tool                           | v2.3      |
| Universal Char (cross-target parity)          | v3.2      |
| Partial hydration on web                      | v3.2      |
| Char CRDT primitives                          | v4.2      |

## DSL

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| Babel TSX with carbon JSX pragma              | v1.0      |
| Source maps                                   | v1.0      |
| AOT-ready lowering                            | v2.0      |
| Macro lowering                                | v2.3      |
| Target-conditional compilation                | v3.2      |
| DSL canonicalization                          | v4.0      |
| Bidirectional AST sync                        | v4.0      |
| LLM-friendly canonicalization                 | v4.1      |

## Plugin SDK

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| Rust plugin SDK                               | v1.0      |
| Zig plugin SDK                                | v1.0      |
| Capability manifest                           | v1.0      |
| Plugin lockfile                               | v1.3      |
| Plugin scaffold                               | v1.3      |
| Plugin local-link mode                        | v1.3      |
| Plugin test harness                           | v1.3      |
| Plugin permission UX                          | v1.3      |
| Plugin docs generator                         | v1.3      |
| WASM plugin runtime                           | v2.4      |
| WASM Component Model / WIT                    | v2.4      |
| Plugin marketplace v1                         | v2.4      |
| Plugin telemetry contract                     | v2.4      |
| Distributed plugins                           | v3.3      |
| Signed plugin registries                      | v3.4      |
| Plugin allow/deny lists (enterprise)          | v3.4      |
| Plugins authored visually                     | v4.0      |
| Plugin hot-swap during AI iteration           | v4.1      |

## Devtools

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| Inspector                                     | v1.0      |
| Network panel                                 | v1.0      |
| Source-mapped panics                          | v1.1      |
| Structured diagnostics + codes                | v1.1      |
| Frame-budget profiler                         | v1.4      |
| Performance regression bot                    | v1.4      |
| Public benchmark page                         | v1.4      |
| Time-travel debugger                          | v2.2      |
| Reactivity graph viewer                       | v2.2      |
| State diff inspector                          | v2.2      |
| Production-safe trace export                  | v2.2      |
| Network + IPC unified timeline                | v2.2      |
| Web devtools bridge                           | v3.0      |
| Distributed devtools (cross-machine)          | v3.3      |
| Inline state inspection in editor             | v4.0      |
| Multi-cursor live inspector                   | v4.2      |
| AI explain-this-state                         | v4.1      |

## Stdlib

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| Layout (flex/grid)                            | v1.0      |
| Form components                               | v1.0      |
| Navigation/router                             | v1.0      |
| Virtualized list                              | v1.0      |
| Theming v1                                    | v1.0      |
| Headless primitives                           | v2.5      |
| Composable theming                            | v2.5      |
| Animation v2 (spring + tween)                 | v2.5      |
| Mobile-aware components                       | v2.5      |
| iOS stdlib variants                           | v3.1      |
| Web stdlib variants                           | v3.0      |
| Token-driven stdlib v3                        | v4.3      |

## Security

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| Code signing                                  | v1.0      |
| Capability manifest                           | v1.0      |
| CSP                                           | v1.0      |
| Sandbox v2                                    | v2.1      |
| Capability forwarding                         | v2.1      |
| Sandbox escape fuzzer in CI                   | v2.1      |
| Plugin signing required (production)          | v2.1      |
| SBOM                                          | v3.4      |
| SLSA L3 attestations                          | v3.4      |
| OIDC for plugin registries                    | v3.4      |
| MDM policies                                  | v3.4      |
| SIEM-shippable audit log                      | v3.4      |
| Audit replay (compliance)                     | v4.4      |

## Mobile / Web

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| iOS research prototype                        | v2.5      |
| iOS GA                                        | v3.1      |
| Android prototype                             | v3.2      |
| Web render-only                               | v3.0      |
| Collaborative web design preview              | v4.2      |

## AI

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| DSL-aware codegen                             | v4.1      |
| AST-patch outputs                             | v4.1      |
| Pair-mode UI                                  | v4.1      |
| Capability-aware suggestions                  | v4.1      |
| Local + cloud LLM choice                      | v4.1      |
| Prompt-pack plugins                           | v4.1      |
| AI training corpus from replays               | v4.4      |

## Enterprise

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| Code signing                                  | v1.0      |
| Private registry                              | v2.4      |
| Plugin lockfiles                              | v1.3      |
| MDM bundles                                   | v3.4      |
| SSO/OIDC for registries                       | v3.4      |
| SBOM + SLSA                                   | v3.4      |
| Governance dashboard                          | v3.4      |
| v3 LTS channel                                | v3.4      |
| Compliance audit replay                       | v4.4      |

## Authoring (visual)

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| Visual editor (canvas + tree + props)         | v4.0      |
| Constraint-aware layout editing               | v4.0      |
| Component library panel                       | v4.0      |
| Editor extension API                          | v4.0      |
| Editor on desktop/web/iPad                    | v4.0      |
| Live multi-cursor                             | v4.2      |
| Comments on nodes                             | v4.2      |
| Design branches + three-way merge             | v4.2      |
| Token spec + Figma plugin                     | v4.3      |
| Sketch plugin                                 | v4.3      |
| Component-from-Figma import                   | v4.3      |
| Round-trip lint                               | v4.3      |
| Brand-pack distribution                       | v4.3      |

## Replay / simulation

| Feature                                       | Delivered |
| --------------------------------------------- | --------- |
| Session record                                | v4.4      |
| Replay runner                                 | v4.4      |
| Test-from-replay                              | v4.4      |
| Multi-user replay                             | v4.4      |
| Compliance audit replay                       | v4.4      |

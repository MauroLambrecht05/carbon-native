# 19 — Multi-Platform Strategy

Cross-platform is what Carbon promises; getting there without becoming the "lowest common denominator" is what makes it valuable.

---

## D-180 — Cross-platform delta

**Decision.** One codebase or platform-conditional features?

**Options.** Strict one-codebase (no `cfg`); conditional compilation everywhere; trait-based abstractions.

**Deep dive.**

Strict one-codebase is a fantasy: real platforms differ. Heavy `cfg(target_os)` everywhere produces unreadable code. Trait-based abstractions are the right shape: define a trait per platform-specific concern (`PlatformWindow`, `PlatformIPC`, `PlatformKeystore`), implement per OS, the rest of the code uses the trait.

Where the abstraction leaks — and it always leaks somewhere — `cfg` is the explicit escape hatch. Document why per case.

**Verdict.** **Trait-based abstractions with `cfg` escape hatches; document each.**

**Confidence.** High. **Rank.** ★★★

---

## D-181 — macOS native dialogs

**Decision.** Cocoa, Catalyst, or SwiftUI bridge?

**Options.** `objc2` direct Cocoa; Catalyst (iOS-style); SwiftUI bridged.

**Deep dive.**

Native dialogs (file picker, save panel, alerts) want native look and feel. Cocoa via `objc2` (or `cacao`) is the proven path. Catalyst is for porting iOS apps. SwiftUI bridging adds a Swift toolchain dependency — overkill for dialogs.

**Verdict.** **Cocoa via `objc2`.**

**Confidence.** High. **Rank.** ★★

---

## D-182 — Windows surface

**Decision.** Win32 + DXGI, WinUI 3, or WinRT?

**Options.** Win32 + DXGI; WinUI 3; WinRT directly.

**Deep dive.**

Win32 is the lowest-level, most stable API. DXGI is the graphics surface. WinUI 3 is Microsoft's modern "store-app" UI framework, useful for in-app widgets but unnecessary for a self-rendered Skia canvas. WinRT is the underlying COM layer.

Carbon needs a Win32 HWND with DXGI swap chain for the GPU surface. WinUI 3 is opt-in for apps that want to host native Windows widgets alongside their Skia content.

**Verdict.** **Win32 + DXGI; WinUI 3 opt-in.**

**Confidence.** High. **Rank.** ★★

---

## D-183 — Linux surface

**Decision.** Wayland, X11, or both?

**Options.** Wayland only; X11 only; Wayland-first with X11 fallback.

**Deep dive.**

Wayland is the future and the dominant choice on modern distros (GNOME, KDE Plasma 6). X11 is still common on niche setups and older systems. The pragmatic stance: wayland-client direct (`smithay-client-toolkit`); X11 via xcb as fallback for systems without Wayland.

GTK and Qt are alternatives but bring large dependencies; Carbon's positioning ("native, no toolkit") rejects them.

**Verdict.** **wayland-client direct; X11 via xcb fallback.**

**Confidence.** Medium. **Rank.** ★★

---

## D-184 — Packaging

**Decision.** OS-native installers or universal format?

**Options.** OS-native (msi, dmg, AppImage/flatpak); universal (Electron-style zipped bundle); both.

**Deep dive.**

OS-native respects platform conventions (Windows wants msi/exe; macOS wants signed dmg; Linux wants AppImage or flatpak). Users expect this; the installer integrates with the OS update mechanism.

Universal formats are simpler but feel foreign. Carbon should ship per-OS native installers as the primary; portable zips for power users who want them.

**Verdict.** **OS-native (msi/dmg/AppImage/flatpak); portable zip secondary.**

**Confidence.** High. **Rank.** ★★

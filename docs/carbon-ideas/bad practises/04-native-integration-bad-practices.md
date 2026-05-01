# 04 — Native Integration Anti-Patterns

The "more native" goal in `findings/` and `suggestions/` is appealing, but most of what makes apps feel native is invisible until it is wrong. This file lists the integrations users notice when they break.

---

## 1. Faking the titlebar

Every cross-platform runtime hits this: should the window have a real OS titlebar, or a custom-drawn one with `decorations: false` + `transparent: true` + a JS drag region?

**Bad:** custom-draw on every platform "for consistency." You inherit:
- Wrong window-management gestures on macOS (no Mission Control double-click-to-zoom).
- Wrong snap layouts on Windows 11 (hover the maximize button → no snap menu).
- Wrong window-shadow rendering on Wayland.
- A drag region that breaks when the user drags onto a child element.

**Better:** prefer the OS titlebar. If brand requires custom, integrate properly:
- Windows 11: implement the snap-layout flyout (`DwmExtendFrameIntoClientArea` + caption-button hit-test).
- macOS: keep traffic lights, just hide the titlebar text (`titlebarAppearsTransparent: true` + `titleVisibility: hidden`). Don't replace the buttons.
- Linux: respect the desktop's CSD/SSD preference.

Pixel-perfect identical titlebars across platforms is a bad goal that takes 6 months to chase and never quite ships.

---

## 2. Not respecting the system menu

macOS menus live in the menu bar at the top of the screen. Windows menus live inside the window. Linux varies (Unity-era global menu, GNOME in-window).

**Bad:** ship a single in-window menu component on all three platforms.

**Why it fails:** macOS users have keyboard shortcuts that depend on menu bar items being there for VoiceOver and global shortcut discovery (Cmd+Shift+? menu search).

**Better:**
- On macOS, populate `NSMenu` via the platform native menu API. Tauri exposes `tauri::menu::Menu`; the runtime should make this a single declaration that maps to the right place per OS.
- On Windows, `SetMenu` for legacy or a custom menu bar in client area.
- On Linux, follow the session's preference (GNOME/KDE/Xfce all differ).

---

## 3. Skipping the macOS responder chain

macOS event handling is `responder chain` — events bubble up `firstResponder → window → app → menu`. Apps that don't participate get unexplained behaviour: Cmd+W doesn't close the window, Cmd+M doesn't minimize, Edit menu items are greyed out.

**Bad:** treat macOS like Windows. Translate WM_KEYDOWN-equivalent events to KeyboardEvents and stop there.

**Better:**
- Window class is an `NSWindow` subclass that participates in the responder chain.
- `Edit > Cut/Copy/Paste/Undo/Redo` menu items have first-responder selectors (`cut:`, `copy:`, `paste:`, `undo:`, `redo:`); the WebView handles them automatically *if* the menu items are first-responder-targeted.
- Default Cmd-shortcuts (Cmd+Q, Cmd+W, Cmd+M, Cmd+H, Cmd+,) work because the menu items are wired to the right selectors.

---

## 4. Wrong drag-and-drop semantics

Drag-and-drop has three layers: (1) starting a drag with the right MIME types, (2) showing the right cursor + drag image, (3) accepting on drop with the right `dropEffect`. WebViews handle most of this; if you're outside the WebView, you handle all of it.

**Bad:**
- Use HTML5 DnD for everything; lose drag-from-file-explorer.
- Accept any drop without filtering MIME types.
- Forget that on macOS, dragging a URL is `public.url`, on Windows it's `CF_HDROP`, on Linux it's `text/uri-list`.

**Better:**
- A single drag-target API at the host level that translates to all three.
- Drag-from-OS-into-window goes to the same handler as drag-from-component-to-component.
- File drops include real `Path` values on the Rust side, not URI strings the user has to parse.

---

## 5. Notifications without per-platform behaviour

Showing a toast is easy. Doing it the way users expect:
- macOS: `UNUserNotificationCenter`, requires `Info.plist` entry, asks for permission, respects Focus modes, can include actions.
- Windows: `ToastNotification` via XML template, uses the AUMID (Application User Model ID) the app must register.
- Linux: `org.freedesktop.Notifications` D-Bus interface, varies wildly per DE.

**Bad:** ship a "notification" API that just shows a window in the corner.

**Why it fails:** users have OS-level notification settings (DnD, Focus, per-app silencing); a fake notification ignores all of them.

**Better:** real OS notifications, with documented limitations per platform (e.g. "Linux notifications cannot include images on KDE if the user has not installed `notification-daemon`").

---

## 6. Background work without OS lifecycle awareness

A "long-running task" on desktop is fine. The same task on mobile, or with macOS App Nap, or with Windows Modern Standby, gets suspended.

**Bad:** assume threads keep running. Wake up, find your network connection died and your timer fired 90 minutes late.

**Better:**
- Listen for OS lifecycle: `NSWorkspaceWillSleepNotification`, `WM_POWERBROADCAST`, `org.freedesktop.login1.Manager.PrepareForSleep`.
- Use OS scheduled task primitives where appropriate: `XPC` background activities on macOS, `BackgroundTaskBuilder` on WinRT, `systemd --user` timers on Linux.
- For mobile (if in scope): `WorkManager` on Android, `BGTaskScheduler` on iOS.
- Document which work survives sleep, which is cancelled, which is resumed.

---

## 7. Not bridging the system theme correctly

Light/dark is the obvious one. The non-obvious ones:
- macOS accent colour (`NSColor.controlAccentColor`) — user-configurable, your buttons should pick it up.
- Windows high-contrast mode (`SystemParametersInfoW(SPI_GETHIGHCONTRAST)`) — different from dark mode.
- macOS reduce-motion (`NSWorkspace.shared.accessibilityDisplayShouldReduceMotion`) — your animations should shorten.
- Increase-contrast — different again from dark mode.
- Reduce-transparency — disable your blur effects.
- Per-app override — macOS allows per-app appearance; respect it.

**Bad:** support dark/light. Ignore the rest.

**Better:** centralise theme tokens; expose every system signal as a token; let the UI library cascade them.

---

## 8. Treating the file system as a flat namespace

`fs.readFile("/tmp/x")` works on Linux and macOS. On Windows, `/tmp` is `C:\Users\<u>\AppData\Local\Temp`. On macOS sandboxed, `/tmp` is per-app. On iOS, there is no shared temp.

**Bad:** hard-code paths. Or worse, hard-code `~/.config/myapp` — wrong on Windows (`%APPDATA%`), wrong on macOS (`~/Library/Application Support/myapp`).

**Better:**
- A `paths` module per OS that returns the right directory for each role: `config`, `data`, `cache`, `state`, `temp`, `documents`, `downloads`.
- Use `directories-rs` (Rust) or its equivalent. Don't reinvent.
- Sandboxed bundles (mac App Store, Windows Store) have additional restrictions; document them.

---

## 9. Spawning child processes carelessly

`Command::new("ffmpeg").arg(...).spawn()` works on Linux. On Windows, it pops a console window. On macOS sandboxed, it fails entirely (sandbox blocks subprocess). On Windows with antivirus active, the spawn can stall 5+ seconds.

**Bad:** assume `Command::spawn` is portable.

**Better:**
- Always set `CREATE_NO_WINDOW` on Windows.
- For shipped helpers, sign them and put them inside the bundle (`Contents/MacOS/<helper>` on macOS, `bin/` on Windows). The OS sees a signed child and doesn't prompt.
- Communicate via stdio or domain sockets, not TCP loopback (firewalls).
- Have a story for the helper crashing: supervisor, restart, surface to user.

---

## 10. Incorrect URL / deep link handling

`myapp://open?id=42` works on every platform but registers differently:
- macOS: `Info.plist` `CFBundleURLTypes`.
- Windows: registry entries under `HKCR\myapp`.
- Linux: `.desktop` file with `MimeType=x-scheme-handler/myapp`.

**Bad:** register at install time, never re-register on update, lose the handler if the user reinstalls without uninstalling.

**Better:**
- Register on first run (idempotent).
- On macOS, handle `application:openURLs:` even if the app is already running.
- On Windows, handle the case where the OS launches a fresh instance with the URL — the existing instance should pick it up via single-instance lock + IPC.
- Test: `myapp://test` from the OS shell, with the app closed and with the app open.

---

## 11. Skipping the "single instance" question

Most desktop apps want at most one running instance. Some want N. Some want N per-user, some want one global.

**Bad:** allow N by default. The user double-clicks the icon twice, gets two instances, both write to the same SQLite DB, file is corrupted.

**Better:**
- Single-instance lock as a first-class option: cross-platform via a `flock` on Linux/macOS + a named mutex on Windows.
- Second instance hands its argv to the first via an IPC channel and exits.
- Allow opt-out per app.

---

## 12. Wrong main-thread discipline

Almost every native UI framework requires that windows, menus, file pickers, accessibility, OpenGL contexts, and Metal devices live on the main thread.

**Bad:** spawn a tokio task that calls `app.show_window()` from a worker; works on Linux, crashes on macOS with "should only be invoked on main thread."

**Better:**
- The runtime exposes `run_on_main(|| { ... })` that posts a closure to the main thread.
- Type-level enforcement where possible: a `MainThreadHandle` that can't cross a `Send` boundary.
- Lints/asserts in debug builds for any UI op outside the main thread.

---

## 13. macOS App Sandbox cargo-culting

The Mac App Store requires the App Sandbox. Some teams enable it for non-MAS distribution "for security." It then breaks features at random — no `~/Documents` access without a `com.apple.security.files.user-selected.read-write` entitlement, no subprocess unless `com.apple.security.inherit`, no network unless `network.client`.

**Bad:** enable sandbox + entitlements you don't understand.

**Better:**
- Enable the sandbox if and only if shipping to the App Store.
- For Developer ID distribution, use Hardened Runtime (which is required for notarization) but not the App Sandbox.
- Document every entitlement and why.

---

## 14. Not registering for the right document types

`Open With → My App` on a `.foo` file requires:
- macOS: `CFBundleDocumentTypes` and `UTExportedTypeDeclarations`.
- Windows: `HKCR\.foo` and `HKCR\Applications\myapp.exe`.
- Linux: `.desktop` `MimeType=`.

**Bad:** ship a "file type association" feature that is just a cosmetic icon registration.

**Better:** the runtime CLI generates all three from a single declaration in the app config.

---

## 15. Tray icons that lie about their state

Tray / menu-bar icons are a UX trap. They are tiny, low-resolution, and the OS scales them differently per density.

**Bad:**
- Use a coloured PNG icon. macOS dark menu bar inverts it badly.
- Animate the icon every second. Drains battery.
- Update text/badge constantly.

**Better:**
- macOS template images (alpha-only, the system colours them).
- Windows: provide both 16×16 and 32×32; ICO is fine.
- Linux: SVG via the StatusNotifierItem D-Bus interface (varies per DE).
- Update the icon only on real state change.

---

## Summary

Native integration is mostly avoiding the temptation to "do it ourselves." The OS APIs exist for a reason — they encode a decade of UX research and accessibility law. The bad practise is shipping a portable approximation; the good practise is wrapping the real OS API behind a portable interface, with explicit per-platform code where the abstraction breaks.

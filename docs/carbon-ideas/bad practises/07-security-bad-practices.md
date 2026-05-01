# 07 — Security Anti-Patterns

A WebView-based runtime is a security boundary on paper and a porous one in practice. Most of the well-known compromises (Notepad++ supply chain, Electron remote module abuse, signed-app abuse) are about boundaries that didn't actually exist.

---

## 1. "The renderer is sandboxed, so we're safe"

Modern WebView renderers (WebView2, WKWebView) use OS process sandboxing — but the runtime exposes IPC commands that *deliberately* exit the sandbox. An XSS in your renderer can call any IPC command the renderer has capability to call.

**Bad:** treat the renderer as the security boundary. Allow `unsafe-inline` script in CSP. Default-allow IPC commands.

**Better:**
- Treat the *capability list* as the security boundary, not the renderer.
- CSP defaults that block inline scripts (`'self'` only). Disable `unsafe-eval`.
- The smallest set of capabilities per window. Each capability is a code-review item.

---

## 2. Capability sprawl

Tauri v2's capability model is more granular than v1's allowlist — and the granularity is itself a footgun. By release time, the capabilities file has 80 entries and nobody reviewed the last 30.

**Bad:** add capabilities reactively as commands fail at runtime. End up with `core:*` allowed on every window.

**Better:**
- Capabilities are codegen'd from `#[command]` declarations, so the set is closed and discoverable.
- Each command's capability is per-window and per-route by default; broadening is explicit.
- A `permission audit` CLI shows the actual capability surface as a tree, with diff vs. previous release.
- Lint: any capability not used by a command in the last release is flagged for removal.

---

## 3. Allowing the renderer to spawn arbitrary processes

The single largest hole in Electron historically was `shell.openExternal` accepting `file://` URLs that ran arbitrary executables. Tauri's `shell` plugin has scopes; users disable them for convenience.

**Bad:** allow `shell:execute` with no scope (or a scope of `["**"]`).

**Better:**
- `shell:execute` requires an explicit allowlist of executables, by absolute path or signature.
- `shell:open-url` validates the URL against a scheme allowlist (`https:`, `mailto:`).
- Default deny for any "spawn" or "open" command.

---

## 4. Trusting the file system path the renderer sent you

```rust
#[command]
fn read_file(path: String) -> Vec<u8> {
    std::fs::read(&path).unwrap_or_default()
}
```

That command lets the renderer read `/etc/shadow`, `~/.ssh/id_rsa`, or `C:\Users\X\NTUSER.DAT`. The renderer is, by your threat model, attacker-controlled (XSS, supply-chain in npm).

**Bad:** parameter is `String`; no validation; no scope.

**Better:**
- `Path` parameter is validated against an allowlist of roots (project dir, user-selected via OS file picker).
- The OS file picker returns a *bookmark* (macOS security-scoped bookmark, Windows future-access list); the renderer never gets the raw path.
- Magic patterns (`..`, NUL bytes, UNC paths, alternate streams) are rejected.

---

## 5. CSP missing or `default-src *`

The Content Security Policy header is the single highest-leverage XSS mitigation.

**Bad:** no CSP. Or `default-src *`. Or copy-pasted from a tutorial without understanding.

**Better:**
- `default-src 'self'`
- `script-src 'self' 'sha256-<hash of inline bootstrap>'` — no `unsafe-inline`, no `unsafe-eval`, no CDNs.
- `connect-src 'self' https://api.your-app.com` — the renderer can only talk to your endpoint and the local IPC.
- `frame-ancestors 'none'`
- Audit at every release; Tauri injects a CSP if you set `app.security.csp` in config — set it.

---

## 6. Loading remote URLs in the main webview

Some apps want a "log in via web" flow. The temptation: open the OAuth URL in the main webview. Now any XSS on that login provider has full IPC access.

**Bad:** main webview navigates to `https://oauth-provider.com/login`.

**Better:**
- OAuth happens in a secondary webview that has *no* IPC capabilities.
- Or, OAuth happens in the system browser (`shell:open-url` with the auth URL); a deep-link returns the token.
- The main webview never navigates outside `tauri://localhost`.

---

## 7. Telemetry without consent

Auto-update pings, crash reports, "anonymous usage statistics" — all valid features. Defaulting them on without consent is a GDPR/CCPA violation in most jurisdictions and a reputational risk.

**Bad:** crash reporter on by default, no opt-out, no privacy policy.

**Better:**
- Off by default, or on with a clear opt-out at first launch.
- Document exactly what's collected.
- Make the data identifiable enough to debug, but not personal (e.g. session ID, not user ID).
- Honor "Do Not Track" / Apple's App Tracking Transparency.

---

## 8. Plugin trust = host trust

A plugin (Rust crate) added to the runtime runs with full host privileges. There is no sandbox between `tauri-plugin-fs` and your app's command handlers.

**Bad:** treat third-party plugins as opt-in libraries; no review, no signature check, no permission scope.

**Better:**
- For runtime-internal plugins: code review, audit dependencies, pinned versions.
- For user-installed extensions (Figma-style): WASM components with WIT-defined interfaces. The host enforces the capability surface; the extension cannot escape.
- Two trust tiers, two install paths; never one.

---

## 9. Supply chain blind spots

`cargo audit` finds known CVEs in dependencies. It does *not* find:
- Maintainer compromise (a maintainer is hacked, ships a malicious patch).
- Typosquatting (`tauri-plugin-fs` vs `tauri-plug1n-fs`).
- Build-time exfiltration (`build.rs` that POSTs `~/.aws/credentials` to a server).

**Bad:** rely on `cargo audit` alone.

**Better:**
- Vendor the lockfile. Re-vet on bumps. `cargo vet` for cross-checked supply chain trust.
- Crev or its successor for community trust signals.
- CI runs builds in a network-restricted container; fails on network egress from `build.rs`.
- SBOM (Software Bill of Materials) generated per release (`cargo cyclonedx` or `cargo sbom`).

---

## 10. Local development with HTTP and dev tools wide open

Tauri's docs explicitly say: "the built-in development server does not support mutual authentication or encryption, never use it on untrusted networks." This warning gets ignored.

**Bad:** dev server on `0.0.0.0:1420`, no auth. Engineer is on a coffee-shop wifi. Anyone on the network can poke at the renderer or inject content.

**Better:**
- Dev server binds `127.0.0.1` only.
- DevTools enabled only in debug builds (`cfg!(debug_assertions)`).
- DevTools connection over a unix socket (or named pipe), not TCP.
- The runtime refuses to start a dev server on a non-loopback interface unless explicitly allowed.

---

## 11. Sensitive data in logs / crash reports

`tracing::info!("got config: {:?}", config)` in a Display impl that includes the API token. Crash report goes to Sentry. Token is now in Sentry. Whoever has Sentry access has the token.

**Bad:** `Debug` impl on every config struct.

**Better:**
- A `Secret<T>` newtype that prints `***`. Wrap every credential.
- `serde` skip-serialize for secrets in IPC.
- Pre-send filter on crash reports: redact known secret patterns.
- Dependency lint: any `Debug` derive on a struct with a `password` / `token` / `key` field is flagged.

---

## 12. SQL/path/shell injection in command handlers

Rust doesn't prevent injection — string concatenation builds a SQL query just as well as in any other language.

**Bad:**
```rust
let query = format!("SELECT * FROM users WHERE name = '{}'", user_input);
```

**Better:**
- Parameterised queries (`sqlx` makes this easy; `rusqlite` requires care).
- For shell: never construct shell commands by string concat; always pass `args` as `Vec<String>`. Disable shell expansion (`Command` does, by default).
- For paths: as in §4, validate against an allowlist; don't concatenate user input into paths.

---

## 13. Hardcoded keys / secrets in the binary

The dev embeds a Stripe API key, a Sentry DSN, an analytics token. The binary ships. The binary is reverse-engineered in 10 minutes.

**Bad:** `const API_KEY: &str = "sk_live_xxx";`

**Better:**
- Ship only public keys (publishable Stripe key, public Sentry DSN — those are designed to be public).
- For private keys: server-side proxy. The app talks to your server; your server holds the secret.
- For per-user tokens: OS keychain (`keyring-rs`). Never plaintext on disk.

---

## 14. Insecure deep-link handling

`myapp://reset-password?token=xyz` is convenient. It is also a way for any web page the user visits to silently invoke `myapp://drop-database`.

**Bad:** every deep-link is a command; no auth.

**Better:**
- Treat deep-link URLs as *user-initiated requests*; show a confirmation for any destructive action.
- Bind tokens to the user session (the deep link's token is checked server-side).
- Whitelist deep-link verbs; reject unknown ones.

---

## 15. No update-channel verification

The user installs from `https://download.example.com/`. Their machine is compromised; DNS or HTTPS is intercepted. The next update is malicious.

**Bad:** trust the TLS cert chain alone. Pin nothing.

**Better:**
- Sign the update manifest with a key whose public half is in the binary. The compromise has to compromise *both* the download server and your signing key.
- Multiple signature requirement (M-of-N) for high-trust products — used by some browsers.
- Public transparency log of releases (binary hashes published to a tamper-evident log; users can verify).

---

## 16. WebSocket / fetch from the renderer to arbitrary endpoints

Even with strict CSP for scripts, `connect-src` is often left as `*` for "the app needs to talk to APIs."

**Bad:** `connect-src *`. The renderer can exfiltrate to anywhere.

**Better:**
- All network traffic goes through Rust commands. The renderer never directly fetches third-party APIs.
- `connect-src` is `'self' tauri://localhost` plus the explicit list of your own domains.
- The host can audit, log, and mock all outbound traffic.

---

## 17. Permissions you can grant but never revoke

`fs:allow-read-text-file` is granted; the user changes their mind. There is no UI to revoke, no remote signal to refresh, no OS-level prompt to re-confirm.

**Bad:** capabilities are baked in at build, never re-checked.

**Better:**
- Capabilities are advertised in the bundle but enforced at runtime against an OS-level permission API where one exists (macOS TCC, Android runtime perms).
- Sensitive permissions (camera, mic, location) gate behind an OS prompt that the user can revoke later.
- Re-prompt periodically for high-risk permissions.

---

## 18. Forgetting the threat model

Different products have different threat models. A code editor (VS Code) treats opened files as untrusted. A Slack-style app treats remote messages as untrusted. A drawing tool may treat nothing as untrusted.

**Bad:** ship without writing the threat model down. Every team member has a different mental model.

**Better:**
- Threat model document committed in the repo (`SECURITY.md` or similar).
- Lists: assets, adversaries, capabilities, mitigations.
- Updated on every release. Reviewed before adding any IPC command.

---

## Summary

Security in a webview-runtime is mostly about the IPC capability surface — the renderer is leaky, the host has the keys, and every command is a potential RCE. The bad practises here are mostly default-allow choices that look convenient and become catastrophic. Default deny, capability surface as the boundary, threat model written down.

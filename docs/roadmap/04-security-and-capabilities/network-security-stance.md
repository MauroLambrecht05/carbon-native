# Network security stance

Carbon-native's networking lives in the `carbon-net` plugin, not in the kernel. The kernel ships under 1.5 MB; rustls + hyper + hickory-dns is 2–4 MB on its own (per `02-binary-size-and-cold-start/`'s breakdown). Pushing networking into a plugin is the only way to keep the kernel small, and it's also the only way to keep the kernel honest about the threat model: an app that doesn't make network calls doesn't load the network plugin and therefore has no network attack surface.

This file is about the security posture of `carbon-net` when it does ship: what TLS version, what root store, what cert pinning, what the update-server connection looks like, what we explicitly defer. The actual networking-feature work — `fetch`-style API surface, HTTP/2 vs HTTP/3, connection pooling — lives in `11-stdlib/carbon-net.md`. This file is the security-posture half.

## What's in scope

The connections carbon-native and its first-party plugins make: the updater pinging `latest.json`, the plugin-fetch flow downloading signed plugin bundles from a URL, app code calling `net.http` through the network plugin to talk to the app's backend or third-party APIs. All of those are mediated by the `carbon-net` plugin, all use rustls, all enforce the security posture described here.

What's not in scope: arbitrary code in the JS engine reaching out to the network through some path that bypasses `carbon-net`. There is no such path. The QuickJS engine has no built-in `fetch`; it has no `XMLHttpRequest`; it has no WebSocket. App code that wants to make a network request goes through `@needs("net.http", origins=[...])` to the `carbon-net` plugin, which mediates and enforces the scope. There is no "user can sneak around the plugin" because the plugin is the only thing that has the OS sockets capability bound at runtime.

## TLS configuration

**TLS 1.3 minimum.** rustls is the implementation, with `aws-lc-rs` as the crypto provider (chosen over `ring` for the FIPS-validated path that some enterprise customers will eventually need; for v1 the choice is largely indistinguishable from `ring`). TLS 1.2 is rejected outright in production; a `legacy_tls` capability exists for the rare apps that need to talk to a legacy server, but it's a separate cap that shows up in the lockfile, threat-classed as `weakened_transport`. We are deliberately making TLS 1.2 noisy in PR review.

**Cipher suites:** ChaCha20-Poly1305 and AES-256-GCM only. ECDHE-only key exchange (X25519 priority, P-256 fallback). No RSA key exchange. No CBC ciphers. The intersection is small and modern; servers that don't support any of it are servers we're refusing to talk to in production.

**Server name indication required.** Connections without SNI are rejected. This kills a class of attacks where a misconfigured server or a poisoned DNS lookup lands the client on a different server; we'd rather fail than connect.

**Encrypted Client Hello (ECH) enabled when present.** ECH hides the SNI from on-path observers. We don't require it (most servers don't publish ECHConfig in their HTTPS RR yet), but we use it when the server publishes it. Future-proofing is essentially free in rustls 0.22+.

**No TLS session-ticket reuse across hosts.** Session ticket reuse across different (host, port, ALPN, SNI) tuples has been a fingerprinting vector. rustls handles this correctly by default; we just don't override.

## Root store

Carbon-native ships its own root store, vendored from the Mozilla CA list, updated per release. We don't use the OS root store.

The argument for vendoring: OS root stores include CAs we don't control. A user with a corporate MITM proxy that injects its own CA into the OS trust store would, with OS-store-trusting code, transparently break out of TLS. With our vendored Mozilla store, the proxy's CA isn't trusted, and the connection fails closed. Apple's App Transport Security policy and Chromium's network stack both ship vendored stores for this reason.

The argument against: legitimate corporate environments do have MITM proxies (DLP, content inspection), and our refusal to honour the OS store breaks those deployments. The mitigation is an enterprise-policy mechanism: a signed enterprise config can install additional trusted CAs into a separate "enterprise" trust slot. The signed config is itself anchored in our own signing chain, so a malicious config can't sneak in. Per-user opt-in to additional CAs is *not* a path; it must be an admin-installed signed policy.

The vendored root store is updated on every release. A release pulls from `mkcert-roots` or the equivalent Mozilla mirror, validates the upstream signature, and bakes the result into the binary. CI fails if the bundled store is more than 90 days stale at release time. We pay attention to upstream Mozilla revocations and CT-discovered MITMs (DigiNotar 2011, Symantec 2018, e-Tugra 2023 are the canonical lessons).

## Certificate pinning

For high-security endpoints — the update server, the plugin-fetch registry, known first-party APIs — we pin SubjectPublicKeyInfo (SPKI) hashes. The pinset is shipped in the binary and rotated through the update channel.

The pinning rules:

- Pin a list of allowed SPKI hashes per host, never a single one. Rotation is by adding a new pin a release before the old one expires, then removing the old one a release after.
- A backup pin is always present; the backup is the public half of an offline-key cert that's never used for serving but exists exclusively as a recovery path. If the primary cert key is compromised and revoked, we can re-issue under the backup pin without bricking installed clients.
- Pin failures are fatal for that connection but not for the app. The app surfaces a clear error ("could not verify update server identity; verify your network connection or report this issue") rather than silently failing or silently downgrading.
- The pinset rotation is itself signed (by the update channel's signing key, which is a separate key from the cert pin). A malicious update can't trivially substitute its own pin because the rotation manifest is signed.

For arbitrary user-supplied endpoints (when the app calls `net.http` to a URL the user provided), we don't pin. Pinning user-supplied URLs would require the user to manage pinsets, which is unrealistic. Those connections rely on standard TLS validation against the Mozilla root store. The `net.http` capability's scope (`Origins(&[...])`) is the orthogonal control: the app is restricted to the origins the user has granted, and within those origins, standard TLS plus CT plus modern cipher requirements is the boundary.

## Hostname allowlist

The `net.http` capability scopes by origin. Enforcement happens in the host HTTP client, not in the plugin: even if a plugin tries to construct a URL outside its scope, the client refuses to dial. This is the same canonicalisation discipline as paths: the URL is resolved at construction time, validated against the scope's compiled origin matcher, and the connection is gated on that match. There is no "the plugin built the URL string at runtime" escape.

The combination of cert pinning per host plus the `net.http` origins allowlist closes a class of attacks: a compromised plugin can't pivot to a hostile URL the user didn't grant, and an attacker who substitutes a cert for an allowed origin can't pass the pin check. Together, the two controls give defense-in-depth.

## Certificate Transparency (CT) and revocation

We require CT SCTs (Signed Certificate Timestamps) per the Apple/Chromium policy: 2 SCTs for certs valid up to 180 days, 3 for longer. A cert without sufficient SCTs is rejected. This catches certs issued by a compromised CA that didn't log to public CT.

OCSP-must-staple is honored for certs that carry the must-staple extension. We don't soft-fail on OCSP responses; if the cert says must-staple and the server didn't staple, we reject. We don't do online OCSP lookups (privacy and latency concerns); we rely on stapling.

CRLite-style revocation push (Mozilla's compact revocation format, or its successor) is on the v1.x watch list. v1 doesn't ship a revocation push; we rely on cert short lifetimes (<= 90 days for first-party certs) plus pin rotation as the practical revocation mechanism.

## What lives in `carbon-net`, not the kernel

The whole TLS stack: rustls + aws-lc-rs + the Mozilla CA bundle. The HTTP client: hyper or `reqwest` (probably `reqwest` for ergonomics; the size delta is small). The DNS resolver: hickory-dns or system resolver, both supported. The pinning machinery, the CT validation, the OCSP-must-staple handling.

Nothing in the kernel knows what TLS is. The plugin handles every byte that goes over the wire. This means an app without networking has zero network attack surface — there's no rustls for an attacker to exploit, no DNS resolver to poison, no CA store to trust against. The plugin model is doing real work here.

The cost is per-frame plugin invocation overhead for `net.http` calls, but those calls are not on the per-frame hot path (they're explicit user-initiated network operations, not part of layout or paint), so the in-process plugin call overhead (~1 µs) is invisible against the network round-trip cost.

## What's deferred

These are real security features that we are deliberately *not* shipping in v1:

**DNS-over-HTTPS (DoH) and DNS-over-TLS (DoT).** The system resolver leaks the names carbon-native is asking about, and a network attacker can poison records even with TLS on the connection that follows. The DoH defense is real but: (1) most users' system resolvers already do DoH if they configure their OS to (Windows 11, macOS Ventura+, modern Ubuntu), and (2) shipping our own DoH resolver in `carbon-net` adds a non-trivial dependency (`hickory-dns` configured for DoH, plus a pinned upstream like Cloudflare or Quad9) and a non-trivial UX (which provider, what fallback). The triage and the source material both treat DoH as v1.x or v2 work. We follow that.

The future shape: an opt-in `carbon-net` configuration that switches the resolver to a pinned-cert DoH provider (Cloudflare 1.1.1.1, Quad9, etc.). When/if it ships, it's behind a `dns.over_https` capability that surfaces in the lockfile. Until then, the default is "use the system resolver, document that this means leaking DNS to the user's network."

**Mutual TLS (mTLS) for arbitrary endpoints.** Plugin-to-server mTLS where the plugin presents a client cert from the keychain is appropriate for enterprise deployments and high-asset-value apps. v1 doesn't ship the certificate-management UX (provisioning, rotation, expiry) needed to make mTLS practical. v1 supports mTLS only for the specific case of the update server when the app is configured for enterprise-strict mode, and even then through a manually configured mTLS keypair stored in the keychain. v1.x considers a more general mTLS UX.

**ECH client config.** rustls supports it; we enable it when present. We do not yet ship the infrastructure to *publish* ECH configs for our own update server. v1 update server is plain SNI; v1.x considers ECH for the update channel.

**QUIC and 0-RTT.** rustls supports QUIC via `quinn`. 0-RTT is a latency win for repeat connections but is dangerous for non-idempotent operations (replay attacks). v1 ships HTTP/2 only. v1.x considers HTTP/3 with 0-RTT explicitly forbidden for non-GET state-changing calls.

**HSTS preload.** Chromium ships an HSTS preload list (the set of hosts known to require HTTPS, baked into the binary). For our update-server domain we hard-fail any plain-HTTP connection unconditionally, but we don't ship a general HSTS preload list (the maintenance burden is real). The pinned-update-server posture is stricter than HSTS for our specific case; we don't generalise.

## What we never do

A few hard-no items:

**No accepting unverified TLS in production.** No "for development convenience" debug mode that disables verification. No `--insecure-tls` flag. The dev mode runs against the same root-store + pinning as production; certs for `localhost` use a Carbon-managed local CA whose root is added to the *dev-only* trust slot through `carbon doctor` (not the production trust slot, not the OS trust store). This means HTTPS `localhost` for dev works without per-developer cert hassle; a release build with a `localhost` cert claiming the local CA fails because the production store doesn't trust the dev CA. Same shape as Tauri's dev-cert UX, with the local CA managed by carbon-native instead of the developer.

**No phoning home.** No telemetry. No "anonymous usage statistics." No crash-reporter that talks to a Carbon-team server by default. The framework makes outbound connections only when the app explicitly asks (`net.http` with origin scope), or when the updater checks for updates (which is itself opt-in via `auto_update = true` in `carbon.toml`).

**No proxy auto-configuration that bypasses our security posture.** We honor `HTTP_PROXY` / `HTTPS_PROXY` env vars (apps in corporate environments need them), but the proxy's TLS connection is still validated against our root store; the proxy's MITM cert is not trusted just because it's a proxy. Corporate environments that need MITM proxies use the enterprise-policy mechanism described above.

**No fallback to plaintext on TLS failure.** If TLS handshake fails, we fail; we do not retry over HTTP. This kills the "downgrade attack on first connection" class.

## Update server specifics

The update server (`updates.carbon-native.example.com` or whatever domain hosts `latest.json`) is the highest-asset connection in the framework. Compromise it and an attacker can ship arbitrary code as a "carbon-native update." The defenses, in order:

1. The connection is pinned. The update server's SPKI hash is baked into the binary; `carbon-net` refuses to talk to a server with a different SPKI.
2. The `latest.json` manifest is signed by an Ed25519 key whose public half is also baked in. Even if the TLS connection is somehow MITM'd (CA compromise, pin rotation gap), the manifest signature mismatch is fatal.
3. The downloaded update binary is signed by the platform-native code-signing chain (Authenticode, codesign, GPG) plus the Carbon-internal `.carbon_sig` (see `code-signing-strategy.md`). Three signatures must all verify before the update is applied.
4. Anti-rollback: the manifest carries a monotonic counter; a downgraded manifest with an older counter is rejected.

This is the same model TUF defines (separate root, targets, snapshot, timestamp keys), simplified for v1 to a single signing key with rotation through the channel. Full TUF (5-role keys with offline root) is the v2 path; v1 single-key + rotation matches Tauri-shape practice and is the right complexity floor.

The update channel is `carbon-net`'s only mandatory consumer. If an app declares `auto_update = false`, the update channel is never opened, and `carbon-net`'s update-server cert pin is dead code in that app. (The plugin still has the code; the OS just never executes it.)

## Effort

Implementing the rustls + Mozilla CA bundle + TLS 1.3 minimum + pinning posture is small if `carbon-net` is being built fresh: ~1 week to wire up rustls correctly, ~3 days for the CA bundle vendoring with CI freshness check, ~1 week for the pinning machinery, ~3 days for the SCT/CT validation. Total ~3 weeks for the security half of `carbon-net`. The networking-functionality work (fetch API, connection pooling, etc.) is separate and lives in `11-stdlib/`.

## Failure modes

**Pin rotation gap bricks the app.** A pinset rotation that hits the field before the new cert is deployed leaves clients unable to talk to the server. Mitigation: backup pins, careful rotation discipline, the ability to ship a "kill-pin" emergency update that rotates pins via the existing-pin-validated channel.

**MITM proxy environments break.** Corporate users behind a TLS-inspecting proxy can't reach our update server because the proxy's cert isn't trusted. Mitigation: enterprise-policy mechanism for adding trusted CAs through a signed config; documented as the way for IT to deploy carbon-native apps.

**OS root store updated to revoke a CA we still trust.** Inverse: a CA Mozilla revokes is still in our vendored store until our next release. Mitigation: 90-day vendored-store freshness check, fast emergency-rerelease path for known-bad-CA cases.

**ECDH curve forced down.** A rare server-side misconfiguration insists on P-256 only; we accept it but log. The downgrade is to P-256, not to RSA, so still acceptable for v1.

**DoS via connection floods.** An app or a compromised plugin opens thousands of connections to exhaust local file descriptors. Mitigation: per-app connection-pool limits enforced by `carbon-net`, with the limit advisory in v1 and capability-gated in v1.x.

## What v1.0 success looks like

The `carbon-net` plugin ships with rustls + aws-lc-rs + a vendored Mozilla CA bundle no older than 90 days. TLS 1.3 minimum. SNI required. Cert pinning for the update server is wired in with backup pins and a documented rotation procedure. The update channel signs `latest.json` with Ed25519 and the public key is baked into the binary. CT SCTs are validated. Apps that don't load `carbon-net` have zero network attack surface. The dev-mode trust slot for `localhost` certs works without polluting the production trust slot.

We don't claim "we are immune to network attacks." We claim a defensible v1 posture: modern TLS, vendored CAs, pinned high-asset endpoints, no plaintext fallback, no telemetry.

## Open sub-questions

1. **Which DoH provider, when it ships?** Cloudflare 1.1.1.1 has good privacy reputation but is one provider; Quad9 is multi-stakeholder but slower. NextDNS is configurable but small. Probably user-choice with sensible defaults; not a v1 question.
2. **What does the enterprise-policy mechanism look like, technically?** A signed `enterprise.toml` that adds CAs and pinset overrides? Where does the signature anchor — to a Carbon-managed root, or to a per-deploy admin root? Probably a per-deploy admin root signed by Carbon; the deploy admin signs their own subordinate. v1.x territory.
3. **Do we ship CRLite-style revocation push?** Probably v2; the operational practice is non-trivial.
4. **What's the maximum cert lifetime we accept?** Apple now caps at 398 days for new issuance; we should match. Older long-life certs are increasingly rare. Pin to 398 days max for new connections; document the rationale.
5. **Do we expose TLS-config tuning to apps?** Probably not in v1 — the secure defaults are the right answer for everybody. Apps that need to talk to a legacy server use the `legacy_tls` capability path; apps that need pinning use the (forthcoming) pinset-config API in v1.x. Tuning surfaces are CVE breeding grounds; we keep them small.

# 10 - Network Security

## What it is

Every network connection a Carbon app makes - from update server
checks to plugin-mediated API calls - has to assume the path is
hostile. This document covers the wire-level controls: TLS version,
certificate validation, pinning, transparency, DNS, and the QUIC
0-RTT trade-off.

## Threat model

- **Network-position attacker** (rogue Wi-Fi, ISP, state-level
  intermediary): can MITM unencrypted or improperly authenticated
  traffic.
- **Compromised CA**: a CA in the user's trust store issues a cert
  for a domain Carbon talks to. Historical: DigiNotar (2011),
  TrustWave (2012), several state-affiliated CAs.
- **Hostile origin**: the server Carbon talks to is malicious or
  compromised; protocols must not assume server trustworthiness.
- **DNS attacker**: spoofs records to redirect Carbon to a hostile
  IP, possibly with a CA-issued cert for the original name.

## Why it changes the landscape

Electron uses the Chromium network stack with its sane defaults.
Tauri uses the platform HTTP client (WinHTTP, NSURLSession,
libcurl), which inherits OS defaults - good on macOS, mediocre on
Windows, variable on Linux. Native frameworks usually use libcurl
or platform clients.

Carbon, with one Rust HTTP client (rustls + hyper or the equivalent),
can mandate TLS 1.3 minimum, ECH, certificate transparency
verification, and key pinning that survives CA compromise.

## Implementation in Carbon

### TLS configuration

Mandatory:

- TLS 1.3 only for new connections; reject 1.2 unless an explicit
  legacy capability is granted by the manifest.
- ChaCha20-Poly1305 and AES-GCM ciphersuites only.
- ECDHE-only key exchange (X25519 priority, P-256 fallback).
- Server-name indication; reject connections without SNI when
  required by the policy.
- ECH (Encrypted Client Hello) enabled when the server publishes
  ECHConfig in HTTPS RR.

Use `rustls` (Rust-native, audited, ring or aws-lc-rs as the crypto
provider) over the OS TLS stack. OS stacks have CA trust we don't
control; rustls lets Carbon ship its own root store.

### Certificate validation

- Verify chain to a Carbon-curated root store (Mozilla's CA list
  vendored, updated per release).
- Require valid CT logs (SCTs) per the Apple/Chromium policy: 2 SCTs
  for certs valid up to 180 days, 3 for longer.
- Reject certificates with weak signatures (SHA-1, MD5).
- Reject certs with very long validity (>398 days for new issuance).

### Certificate pinning

For high-security endpoints (the update server, the plugin registry,
known first-party APIs), pin SubjectPublicKeyInfo hashes:

- Pinset is shipped in the manifest; rotation managed by the update
  mechanism (so a bricked pinset can be recovered without forcing a
  user reinstall).
- Backup pin always present; advance new pins one release before the
  current pin expires.
- Pin failures are fatal for that connection but not for the app;
  surface a clear UI.

### Hostname allowlist

The `net.http` capability scopes by URL prefix. Enforce in the host
HTTP client; the JS/plugin side never passes a URL that is not in
the granted scope. Combined with cert pinning per host, an attacker
cannot pivot a compromised plugin to a hostile URL the user did not
grant.

### DoH / DoT

DNS-over-HTTPS / DNS-over-TLS. The system resolver leaks the names
Carbon is asking about, and a network attacker can poison records
even with TLS on the connection that follows (because the Subject
Alternative Names matched).

Carbon should:

- Use the system resolver by default (respects user's choice).
- Offer an opt-in DoH resolver pointing at Cloudflare or Quad9 with
  a pinned cert.
- Always verify the cert against the pinset, not the hostname-only
  match - a poisoned record gives the attacker the IP, but not the
  cert.

### QUIC and 0-RTT

QUIC adopted via `quinn` (rustls under the hood). 0-RTT lets a
client send application data on the first flight, which is great
for latency and dangerous for replay - 0-RTT data has no forward
secrecy and can be replayed by an active attacker.

Policy:

- Enable 0-RTT only for idempotent operations explicitly marked as
  such in the API surface.
- Forbid 0-RTT for any state-changing call (POST equivalents,
  signing, payment).
- Reject 0-RTT replay at the server side as well (anti-replay window
  + nonce check).

### mTLS

Plugin-to-server channels and host-to-server update channels can use
mTLS where the server identity is well-known:

- Client cert from the hardware-backed keystore (see `09`).
- Server cert pinned.
- Both sides reject anonymous DH; require client auth completion.

This is overkill for most apps but appropriate for enterprise
deployments or anywhere the asset value justifies the operational
cost.

### HSTS

Hard-fail for plain http to known-https origins. Carbon's HTTP
client should ship a preload list (Chromium's HSTS list vendored,
updated per release) and refuse cleartext connections to listed
hosts.

### OCSP stapling

OCSP-must-staple respected. Reject revoked certs even when the
network is partitioned (cached responses with appropriate validity
window).

### Connection reuse and 0-RTT data segregation

Reuse TLS sessions across connections only when the destination is
the same exact tuple (host, port, ALPN, SNI). Cross-host reuse is
forbidden because session ticket reuse across hosts has been a
fingerprinting vector.

### IPv6, happy-eyeballs, fallback

Standard. Document the order; do not let a happy-eyeballs race
fall back to insecure fallback (HTTP/1.1 over plain TCP).

## Costs

- TLS 1.3 only: small. Rejecting a few legacy servers; document
  the manifest opt-in for legacy.
- Pinning: ongoing rotation effort; risk of bricking.
- DoH: latency cost on first resolution; cache aggressively.
- mTLS: certificate management; HSM provisioning.
- ECH: requires server-side support; just enable when present.

## Failure modes

- Pinset becomes incorrect (the server rotated keys); app can no
  longer reach its own backend. Mitigation: backup pins, rotation
  via update channel, recovery via a kill-pin update path.
- A user behind a corporate MITM proxy that re-issues certs from a
  trusted CA. Carbon's pin rejects the proxy. Mitigation: provide an
  enterprise-policy mechanism that explicitly relaxes pinning, only
  via signed enterprise config, never via per-user opt-in.
- DoH server is blocked by the network. Fall back to system
  resolver; surface the degradation in dev mode.
- 0-RTT replay slipping through. Mitigation: server-side anti-replay;
  do not enable for state-changing calls.

## Prior art

- *Chromium net stack* - the production reference.
- *rustls + ring + aws-lc-rs* - the Rust ecosystem; battle-tested,
  audited.
- *Mozilla CA list* - the curated root store everyone uses.
- *Apple App Transport Security* - mandatory TLS for App Store apps;
  the policy Carbon should match.
- *Android Network Security Config* - manifest-driven pinset and
  cleartext policy.
- *Certificate Transparency* (RFC 6962) - public log of every cert.
- *Let's Encrypt + ACME* - operational, not security per se, but
  relevant for any first-party PKI.
- *WireGuard / Noise IK* - the model for IPC channel auth (`06`),
  not for general HTTPS.
- *Encrypted Client Hello* (draft RFC) - hides SNI.
- *DNS over HTTPS* (RFC 8484) - the DoH spec.
- *RFC 8446* - TLS 1.3.
- *3CX 2023 incident* - cleartext channel allowed pivot through the
  build pipeline. Cautionary.

## Concrete recommendations

1. Use rustls with a Carbon-vendored Mozilla root store; mandate
   TLS 1.3.
2. Enforce CT, OCSP-must-staple, HSTS preload; reject SHA-1, weak
   ECDH groups, large validity windows.
3. Pin SPKIs for known endpoints; rotate via the update channel
   with backup pins.
4. DoH opt-in with a pinned resolver; combined with destination
   pinning, DNS becomes a routing hint, not a trust anchor.
5. Forbid QUIC 0-RTT for state-changing calls; mark idempotent
   calls explicitly.

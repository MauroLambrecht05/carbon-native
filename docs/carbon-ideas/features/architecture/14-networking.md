# 14 — Networking

The networking stack is where binary size, security, and latency converge. Carbon should make conservative defaults that pay back over years.

---

## D-130 — TLS stack

**Decision.** rustls, native-tls, or openssl?

**Options.**
- **rustls**: pure Rust.
- **native-tls**: thin wrapper around platform TLS.
- **openssl**: ubiquitous C library.

**Tradeoff matrix.**

| Option | Memory safety | Audit surface | Binary size | Cert store | Perf |
|---|---|---|---|---|---|
| rustls | ++ | ~30 KLOC | + (~700 KB) | bundled or platform | + |
| native-tls | + | ~30 KLOC + platform TLS | ++ (uses OS) | always platform | + |
| openssl | − | ~500 KLOC | − (~3 MB) | bundled or platform | + |

**Deep dive.**

rustls is the right answer in 2026. Memory-safe, smaller attack surface (~30 KLOC vs openssl's ~500 KLOC), no historical CVE rate, comparable perf, and increasingly mature (used in production by Cloudflare, Discord, the Rust ecosystem). The cost is a slightly larger binary than native-tls, but native-tls drags in platform-specific TLS code with its own bug history.

openssl remains the lingua franca but its complexity is a permanent liability. Only use it when forced (by a dep that requires it, by FIPS compliance for some markets).

**Verdict.** **rustls.**

**Confidence.** High. **Rank.** ★★★★

---

## D-131 — HTTP client

**Decision.** Layered (hyper + reqwest), low-level (raw hyper), or alternative (ureq)?

**Options.** hyper + reqwest; hyper alone; ureq (sync); isahc (curl-based).

**Deep dive.**

reqwest provides ergonomic API on top of hyper; for a desktop app shell that calls a few endpoints, this is the right level. ureq is sync-only; isahc binds curl which brings its own dependency footprint.

Use reqwest by default, drop to hyper directly if a specific endpoint needs low-level control (custom timeouts per stage, custom connection management).

**Verdict.** **hyper + reqwest.**

**Confidence.** High. **Rank.** ★★★

---

## D-132 — HTTP/3 default

**Decision.** Enable HTTP/3 by default?

**Options.** On; off (with feature flag); off (no flag).

**Deep dive.**

HTTP/3 (QUIC) wins on handshake latency and head-of-line blocking but costs CPU per byte (2–3× TCP+TLS in current implementations). Middlebox compatibility is improving but imperfect.

For an app shell making a few calls per second, HTTP/2 is fine. For an app pulling continuous data from a known-friendly server, HTTP/3 is a win. The right default for v1 is "off, feature-flag opt-in"; v2 flips to "on with TCP fallback" once the libraries mature.

**Verdict.** **Off in v1 (feature-flag); on in v2.**

**Confidence.** Medium. **Rank.** ★★

---

## D-133 — DNS resolver

**Decision.** System resolver (`getaddrinfo`) or async (hickory-dns)?

**Options.** Blocking `getaddrinfo` via thread pool; hickory-dns async; both.

**Deep dive.**

`getaddrinfo` is synchronous and can hang on a misbehaving resolver. Wrapping in `spawn_blocking` masks the issue at thread cost. hickory-dns is async, supports DoH/DoT, and gives application-level control over the resolver.

For a desktop app, hickory-dns is the right answer for any network call worth measuring. It costs ~150 KB binary and a separate dep.

**Verdict.** **hickory-dns; system resolver fallback for compatibility.**

**Confidence.** Medium. **Rank.** ★★

---

## D-134 — Certificate roots

**Decision.** Bundle webpki-roots or use OS roots?

**Options.** webpki-roots embedded; OS root store; both.

**Deep dive.**

OS root stores are user-managed: corporate environments install MitM CAs; users sometimes install self-signed roots. For app traffic where the developer controls the endpoint (update, telemetry), pin the operator's certs and use webpki-roots only as a last-resort fallback.

For third-party APIs (any URL the app might fetch), use OS roots — that's the trust the user already has.

**Verdict.** **webpki-roots embedded for operator endpoints (pinned); OS roots for general traffic.**

**Confidence.** Medium. **Rank.** ★★

---

## D-135 — Connection pooling

**Decision.** Pool size and idle timeout per host?

**Options.** Unlimited (reqwest default); small pool (4 per host); per-call.

**Deep dive.**

A new TLS connection costs 1-2 RTTs (50-200 ms). Pooling amortises that. For a desktop app, 4-6 concurrent connections per host covers any reasonable usage; idle timeout of 60 s preempts CDN-side closures.

**Verdict.** **4 per host, 60 s idle.**

**Confidence.** High. **Rank.** ★

# 16 — Devtools and Observability

Observability is the difference between "works on my machine" and "we know what's happening in production." Devtools determine how fast a developer can investigate "why is this slow."

---

## D-150 — Observability format

**Decision.** OpenTelemetry, Prometheus, or custom?

**Options.** OpenTelemetry (OTLP); Prometheus only; custom binary; multiple.

**Deep dive.**

OTLP is the emerging standard for traces, metrics, and logs unified. Adoption is real (every major observability vendor supports it). The schema is well-thought, and the client libraries are mature.

For Carbon, emit OTLP from the host. Apps that want to send their telemetry elsewhere can swap the exporter without changing their instrumentation. Prometheus-text-format is supported as an alternative for metrics-only deployments.

**Verdict.** **OpenTelemetry (OTLP); Prometheus exporter as alternative.**

**Confidence.** Medium. **Rank.** ★★★

---

## D-151 — Tracing crate

**Decision.** Logging library?

**Options.** `tracing` + `tracing-subscriber`; `log` + `env_logger`; `slog`; custom.

**Deep dive.**

`tracing` is the modern Rust standard: structured, span-aware, integrates with OTel via subscriber, near-zero overhead when filtered out. `log` is older and lacks span context. slog has its merits but the ecosystem has converged on tracing.

Carbon should commit to tracing throughout. Performance-critical paths use the binary log channel (D-219 in the perf dossier) but expose to tracing subscribers for unified observability.

**Verdict.** **tracing + tracing-subscriber.**

**Confidence.** High. **Rank.** ★★★★

---

## D-152 — Devtools wire format

**Decision.** Custom protocol, Chrome DevTools Protocol-compatible, or both?

**Options.** Custom JSON-RPC; CDP-compatible; both (custom + CDP shim).

**Deep dive.**

A custom protocol is what Carbon needs to expose its own primitives (signal graph, scene graph, plugin state). A CDP shim lets developers use Chrome DevTools as a familiar UI for the parts that map (console, network, source).

The right path: ship custom JSON-RPC for Carbon-native concerns; add a CDP shim later for compatibility with existing tools. Both can run on the same WebSocket port via subprotocol negotiation.

**Verdict.** **Custom JSON-RPC v1; CDP shim v2.**

**Confidence.** Medium. **Rank.** ★★★

---

## D-153 — Metrics

**Decision.** Push or pull, what format?

**Options.** Prometheus pull (`/metrics` endpoint); push gateway; OTLP push.

**Deep dive.**

For a desktop app, pull-based metrics don't fit (the app isn't a server, no scraper). Push with OTLP is the right pattern when telemetry is enabled (with consent, per the privacy dossier).

For local dev, expose a Prometheus-text endpoint on a localhost port; useful for `curl localhost:9000/metrics` during debugging.

**Verdict.** **OTLP push for production, Prometheus text on localhost for dev.**

**Confidence.** Medium. **Rank.** ★★

---

## D-154 — Crash reporting

**Decision.** Sentry, Crashpad, or custom?

**Options.** Sentry (hosted); Crashpad (in-process minidump); custom.

**Deep dive.**

Crashpad is Chromium's crash handler, designed for out-of-process minidump generation. It survives address-space corruption, runs in a separate process, and writes minidumps that any standard symbolicator can read.

Sentry is a hosted service with good UI. The right pattern is Crashpad as the crash handler; minidumps post to either Sentry or a self-hosted symbolicator.

For untrusted apps, the operator chooses. The host engine ships with the Crashpad-side machinery; uploading is opt-in per consent (D-150 above).

**Verdict.** **Crashpad as collector; Sentry or self-hosted as backend.**

**Confidence.** High. **Rank.** ★★★

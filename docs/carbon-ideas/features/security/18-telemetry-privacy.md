# 18 - Telemetry and Privacy

## What it is

Telemetry is the practice of phoning home with diagnostic data so that
the people who maintain the software learn how it behaves in the real
world. The privacy question is what gets sent, who can read it, and
whether the user has any meaningful say.

The honest position: telemetry is genuinely useful. Crash reports,
performance percentiles, and feature-usage histograms shorten the
distance between "users hit a bug" and "the bug is fixed." The
dishonest position is the one most software adopts: collect everything,
ship by default, document grudgingly, treat opt-out as a UX cost rather
than a right.

Carbon's posture: off by default, opt-in with informed consent,
cryptographically structured so that even the operator cannot
de-anonymise the firehose.

## Threat model

- **The operator themselves** as a privacy adversary. Treat the team
  shipping Carbon as untrusted with respect to its users. This forces
  the design to include cryptographic guarantees, not policy ones.
- **A future acquirer**. Today's operator may be different from
  tomorrow's. Data that exists in some warehouse will outlive the
  privacy policy.
- **A subpoena, NSL, or breach**. Data the operator has, the operator
  can be compelled to release. The defence is *not having it*.
- **A network-position adversary** intercepting telemetry uploads.
  Mitigated by TLS 1.3 + cert pinning, covered in
  `10-network-security.md`.

## What changes the landscape

The default telemetry pattern in commercial software is "collect first,
filter later, ask never." Mozilla broke ground with the per-probe
opt-in model and the Glean SDK. Apple shipped CrowdSourced Differential
Privacy in iOS 10 onwards. Signal famously collects nothing. The
trajectory is clear, but most native shells lag a decade behind.

Carbon should be on the leading edge: the user sees, in plain text,
what is collected; the operator cannot link two reports to the same
device; reports are batched and randomised so timing is not a fingerprint.

## Implementation in Carbon

### Default state

```text
On first run:
    no telemetry uploads
    no crash uploads
    no usage histograms
    no anonymous identifier generated
A consent dialog appears once, with three independent toggles:
    [ ] Crash reports
    [ ] Performance and feature usage
    [ ] Trial features (research-grade, may include richer data)
Each toggle has a "what does this send" expandable that shows real
example payloads. No dark patterns; default unchecked.
```

The on-disk state is a single TOML in the per-user config directory.
The runtime checks it on every potential telemetry call site through
a `Consent` capability that has to be presented to the telemetry
client. A function that doesn't hold the capability cannot enqueue an
upload, by type. This is the same capability pattern as the rest of
the security model (see `01-capability-model.md`).

### Anonymity by construction

The fastest way to make telemetry safe is to stop being able to link
records. Three layers:

1. **No persistent identifier**. Each upload uses a fresh ephemeral
   ID. No installation UUID. No hashed MAC. No advertising ID. The
   common pattern of "anonymous but consistent ID" is just an
   identifier; reject it.
2. **k-anonymous aggregation**. Performance and usage data go through
   on-device bucketing: histograms, not individual events. Counters
   reset on upload. Bucket boundaries are picked so any single user's
   contribution is statistically indistinguishable from k=1000 other
   users.
3. **Differential privacy where it pays**. For probes that genuinely
   need per-event granularity (e.g., a string-valued feature flag),
   apply local differential privacy (Apple's RAPPOR-style mechanism,
   or simpler: bounded-error randomised response). Tune epsilon per
   probe, document it, never set epsilon high enough that an
   individual record is identifying.

### Crash reports

Crash reports are the highest-value, highest-risk telemetry. A stack
trace is anonymous; the heap snapshot in a minidump is decidedly not.

Carbon's crash pipeline:

- Use Crashpad (Chromium's library) for minidump generation; it has
  the best out-of-process write semantics across platforms.
- Strip the minidump on-device before upload: redact stack memory,
  heap regions, register values containing pointers into known data
  regions (configurable allowlist).
- Upload over TLS 1.3 with cert pinning; reject the upload if pinning
  fails (do not fall back to system roots).
- Server retains for 90 days max, then aggregate-and-delete.
- The user can view every crash report queued for upload in a local
  UI before sending; uploads are batched daily, not on the next
  launch, to break the timing fingerprint.

### Telemetry channel separation

Three channels, three keys, three retention policies:

| Channel | Frequency | Retention | Encrypted-at-rest key |
|---|---|---|---|
| Crashes | When they happen, batched | 90 days | Per-channel symmetric |
| Aggregates | Daily | 18 months | Per-channel symmetric |
| Trials (opt-in) | Weekly | Bounded by experiment | Experiment-scoped key |

Channels do not share IDs. A crash report cannot be linked to an
aggregate report from the same device.

### Logging hygiene

Logs are telemetry's adjacent risk. The host's logging crate must:

- Refuse to log values of types implementing the `Secret` marker.
- Strip filesystem paths of usernames (`/home/alice/x` → `/home/<user>/x`).
- Strip URL query strings (anything after `?`).
- Truncate strings longer than 256 bytes by default (configurable).
- Never log raw user input or plugin output without explicit redact pass.
- Sample rather than store at debug level by default.

These rules apply equally to log files saved on disk and to log lines
that ride along in crash reports.

## Costs

Performance: per-event counter increment is sub-nanosecond; daily
batched upload is one network round trip with a few KB payload.
Differential privacy noise generation is microseconds. None of this is
on the hot path.

Engineering cost is significant up front. Glean-style probe registry,
on-device bucketing library, redaction pass for minidumps, consent UI
that meets GDPR Recital 32. Budget six engineer-weeks for the first
implementation, two engineer-days per new probe thereafter.

UX cost: a one-time consent dialog. Done well, it's invisible. Done
badly, it's the first impression of your app.

## Failure modes

- **Logged secrets**. The single most common privacy bug. Mitigation:
  the `Secret<T>` newtype that *cannot* derive `Debug` or `Display`
  (covered in `19-secrets-handling.md`).
- **Plugin telemetry**. A plugin can ship its own telemetry, and from
  the user's perspective it's all "Carbon." Mitigation: plugins
  declare a `telemetry` capability in the manifest; the host inspects
  outbound network calls from plugin processes against it; the consent
  UI lists every plugin that asked, separately from the host.
- **Server breach**. Even with 90-day retention, a breach in window
  reveals data. Mitigation: warehouse encryption with HSM-backed keys,
  no production access for engineers, audit logs for queries.
- **Re-identification through join attacks**. Multiple probes
  individually anonymous can sometimes be joined. Mitigation: privacy
  review for every new probe, internal audit testing join attacks.

## Compliance posture

GDPR (EU), CCPA/CPRA (California), LGPD (Brazil), PIPEDA (Canada),
APPI (Japan), POPIA (South Africa). The good news is that they all
converge on the same core requirements: lawful basis, informed
consent, data minimisation, right to access, right to delete, breach
notification. A genuinely off-by-default design covers most of them
trivially.

The trap is "legitimate interest" reasoning that justifies collection
without consent. Refuse it; require consent. The legal cost saving is
real (no DPIA paperwork) and the UX cost is one dialog.

## Prior art

- **Mozilla Glean**: the reference implementation of consent-aware
  probe-typed telemetry. Open source, multi-platform, well-documented.
  Carbon should consider adopting it directly rather than rolling its
  own.
- **Apple's Differential Privacy (DP)**: 2016 onwards, used for
  emoji-frequency, web-domain prevalence, health typing. Real DP at
  scale. Their privacy budget accounting is good.
- **Tor's anonymous bug reporting**: a high-bar reference for not
  knowing who your reporters are.
- **Signal's "we collect nothing"**: the limit case. Carbon won't
  go that far, but the gap between "nothing" and "Glean opt-in" is
  smaller than people think.

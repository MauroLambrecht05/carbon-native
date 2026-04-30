# Observability and Telemetry

> A framework that doesn't emit standard telemetry forces every adopter to hand-roll their own. The right move is to commit to OpenTelemetry semantic conventions on day one, ship structured tracing in the Rust core, and document a query DSL story (PromQL/LogQL) so users know what to point at the metrics endpoint. None of this is exotic — but skipping it is the difference between "production-ready" and "homework."

## OpenTelemetry semantic conventions
**What it is:** Standardized attribute names for traces/metrics/logs.
**Superpower:** Cross-vendor portability — emit `http.request.method` consistently and every backend understands it. Defines spans, attributes, resource detectors.
**Where it plugs in:** Mandatory baseline. Emit OTel-conformant spans for IPC commands, plugin lifecycle, window ops, sync events.
**Maturity:** v1.x conventions stable.
**Home:** https://opentelemetry.io/docs/specs/semconv

## Rust `tracing`
**What it is:** Structured, span-based logging/tracing for Rust.
**Superpower:** `#[instrument]` adds zero-boilerplate spans; subscribers do the dispatch — JSON, OTel, console, fmt — all swappable.
**Where it plugs in:** Default observability layer for the framework's Rust core. Pair with `tracing-opentelemetry` for OTel export.
**Maturity:** Stable.
**Home:** https://docs.rs/tracing

## PromQL
**What it is:** Query language for Prometheus time-series.
**Superpower:** Range vectors, label matchers, recording rules — *the* metrics query DSL.
**Where it plugs in:** Frame the framework's metrics emission against Prom-friendly conventions. Document common queries (p99 IPC latency, plugin error rate).
**Maturity:** Industry-standard.
**Home:** https://prometheus.io/docs/prometheus/latest/querying/basics

## LogQL
**What it is:** Loki's PromQL-shaped log query DSL.
**Superpower:** Same mental model as PromQL but for logs; cheap log storage with label-based indexing.
**Where it plugs in:** Pair with Prom for the recommended observability stack. Same labels work across metrics and logs.
**Maturity:** Stable.
**Home:** https://grafana.com/docs/loki/latest/query

## OTel Collector pipeline
**What it is:** Vendor-neutral telemetry pipeline configured via YAML.
**Superpower:** Receivers/processors/exporters compose into a graph; ship one collector binary, retarget any backend.
**Where it plugs in:** Recommended deployment shape — framework emits OTLP, collector handles the rest.
**Maturity:** Battle-tested.
**Home:** https://opentelemetry.io/docs/collector/

## Riemann (concept)
**What it is:** Stream processing for monitoring events with a Clojure DSL.
**Superpower:** Compose `where`/`by`/`rollup` predicates to define alerts as code.
**Where it plugs in:** Inspirational only — the streaming-predicate DSL maps onto a "subscribe to a slice of telemetry" primitive. Adoption is declining.
**Maturity:** Mature; declining usage.
**Home:** https://riemann.io

## eBPF / bpftrace (honorable mention)
**What it is:** Kernel-side instrumentation language for Linux.
**Superpower:** Attach probes to kernel/user functions without recompile; bpftrace is a high-level DSL over eBPF.
**Where it plugs in:** Niche — useful for diagnosing native plugin perf at the syscall level. Not a daily framework concern.
**Maturity:** Production (Linux only).
**Home:** https://github.com/iovisor/bpftrace

## Recommendation for this framework

**Three things to commit to up front, all boring.**

First, **`tracing` is the default observability layer in the Rust core**. Every IPC command goes through `#[instrument]`; every plugin lifecycle event is a span; every async boundary preserves the span context. The entire emission story is "attach a subscriber" — and the subscriber zoo (`tracing-subscriber`, `tracing-opentelemetry`, `tracing-bunyan-formatter`) means users pick their backend without you knowing or caring.

Second, **emit OpenTelemetry semantic conventions verbatim**. Every span name, every attribute key — copy them from the OTel spec. `http.request.method`, `code.namespace`, `service.name`, `code.function` are not negotiable. The reason: a user's existing observability backend already knows these names, and they don't want a custom dialect for the framework. This is the lowest-effort, highest-leverage decision in the whole telemetry story.

Third, **document the PromQL/LogQL queries that matter** in framework docs. p99 IPC command latency, plugin error rate by plugin id, sync round-trip latency, window-event throughput — ship a `dashboards/` directory with example Grafana JSON. This is what separates "we emit metrics" from "we have observability." Loki's LogQL shares the label model with PromQL, so the same labels (`framework.version`, `plugin.id`, `command.name`) work across both.

**Recommend the OTel Collector as the deployment shape.** Framework emits OTLP, collector ships it wherever — Prom, Loki, Jaeger, Tempo, Datadog, Honeycomb, anything. This is the vendor-neutrality pitch and it costs you nothing to honor.

**eBPF is a power tool for native plugin debugging on Linux.** Worth a footnote in advanced docs. **Riemann** is conceptual: its predicate DSL is the right shape for "alert me when this slice of state misbehaves," but the project itself is in maintenance mode and OTel + Prom alerting fills the gap.

The honest tradeoff: every framework promises "observable by default" and most ship `eprintln!`. The differentiator is committing to one set of names — OTel's — from day one and never deviating.

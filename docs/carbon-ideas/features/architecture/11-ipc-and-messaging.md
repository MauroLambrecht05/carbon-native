# 11 — IPC and Messaging

The IPC layer carries every JS↔Rust call, every plugin event, every cross-process message. Its per-call cost is the floor under any user-visible latency in the app.

---

## D-100 — IPC transport

**Decision.** What carries bytes between host and plugin (or host and JS)?

**Options.**
- **Shared-memory ring buffer** (lowest latency).
- **Unix domain sockets** (portable, kernel-mediated).
- **Named pipes** (Windows equivalent of UDS).
- **Mach ports** (macOS, low-latency).
- **io_uring** (Linux, async).

**Tradeoff matrix.**

| Option | Latency | Throughput | Backpressure | Portability |
|---|---|---|---|---|
| Shared-memory ringbuffer | ++ (50 ns) | ++ | + | n/a (same machine) |
| Unix domain socket | + (1–5 µs) | + | + | Unix |
| Named pipe | + (similar) | + | + | Windows |
| Mach port | ++ (1 µs) | + | + | macOS |
| io_uring | + | ++ | + | Linux 5.x+ |

**Deep dive.**

For same-process plugin communication, shared-memory ring buffers win on every axis: no syscalls, no kernel buffer copies, no scheduler latency. Producer writes into a memory region with cache-line-aligned slots; consumer reads. Wakeup is via `eventfd`/`Win32 event`/`semaphore` to let the consumer sleep when idle.

For cross-process, the kernel mediates. Unix domain sockets are well-tuned (kernel buffer copy is zero-copy with `splice`); named pipes are the Windows equivalent. Mach ports on macOS have the lowest cross-process latency but require Apple-specific code.

io_uring is the modern Linux primitive: a shared-memory ring between user space and the kernel, batching syscalls. For a Carbon scenario where most IPC is local, the win is moderate; io_uring shines with high-fanout I/O (servers, not desktop apps).

**Verdict.** **Shared-memory ringbuffer for in-process; named-pipe / Mach / UDS for cross-process; io_uring opt-in on Linux.**

**Confidence.** Medium. **Rank.** ★★★★

---

## D-101 — Codec

**Decision.** Wire format for IPC messages.

**Options.** MessagePack; postcard; bincode; FlatBuffers; Cap'n Proto; rkyv; custom.

**Tradeoff matrix.**

| Codec | Encode | Decode | Zero-copy | Schema | Size |
|---|---|---|---|---|---|
| MessagePack | + | + | No | Loose | + |
| postcard | ++ | ++ | No | serde | ++ |
| bincode | ++ | ++ | No | serde | + |
| FlatBuffers | 0 | ++ | Yes | Schema | 0 |
| Cap'n Proto | 0 | ++ | Yes | Schema | 0 |
| rkyv | ++ | ++ | Yes | Rust-only | + |

**Deep dive.**

Carbon needs two protocol planes: a stable cross-version host↔plugin protocol (where schema migration matters), and a tightly-coupled host↔JS-bridge plane (where speed dominates).

For host↔plugin: MessagePack in v1. It's the language-agnostic lingua franca, has implementations in every plugin language, and is extensible. The cost is decode allocations.

For host↔JS bridge: postcard. Carbon controls both sides, so the codec can be Rust-specific. postcard is one of the fastest serde-compatible binary codecs, with deterministic output and zero schema overhead.

For zero-copy fast paths (plugin sends a 4 MB image): rkyv. Plugin writes archived form into shared memory; host reads in place. No deserialization at all.

**Verdict.** **MessagePack v1 (host↔plugin); postcard for typed paths v2; rkyv for zero-copy hot paths.**

**Confidence.** High. **Rank.** ★★★

---

## D-102 — Framing

**Decision.** How are messages delimited on the wire?

**Options.** Length-prefixed (varint); fixed header; self-describing.

**Deep dive.**

Length-prefixed framing with a varint length is the standard, low-overhead choice. The reader peeks the length, allocates (or reserves space in the ring buffer), reads the body. Bound-check the length to a maximum (4 MiB by default) so a malformed sender cannot trigger an OOM.

Self-describing formats (where each message carries its type) waste bytes; the protocol can imply type from context.

**Verdict.** **Length-prefixed (varint), single message, max 4 MiB.**

**Confidence.** High. **Rank.** ★★★

---

## D-103 — Linux IO primitive

**Decision.** epoll, io_uring, or hybrid?

**Options.** epoll (legacy, simple); io_uring (modern, batched); hybrid (io_uring when available).

**Deep dive.**

io_uring (Linux 5.1+) batches syscalls in user-space rings; epoll requires one syscall per ready event. For Carbon's IO patterns (file reads, IPC reads, network reads), io_uring is 10–30% faster on busy paths and similar on quiet ones.

The cost: io_uring has had several CVEs (sandbox escapes via offline submission queues) and is sometimes disabled by hardened distros. The fallback to epoll must work everywhere.

**Verdict.** **io_uring when available, epoll fallback. Detect at runtime.**

**Confidence.** Medium. **Rank.** ★★★

---

## D-104 — Windows IPC

**Decision.** Named pipes, ALPC, or shared memory?

**Options.** Named pipes (`tokio::net::windows::named_pipe`); ALPC (undocumented but fast); shared memory + event objects.

**Deep dive.**

Named pipes are the documented, supported choice; tokio integration is mature. ALPC is what Windows itself uses internally for low-latency IPC but isn't in the public SDK; using it ties to a specific Windows version.

Shared memory plus event objects (the same pattern as the Unix shared ringbuffer + eventfd) works on Windows via `CreateFileMapping` and `CreateEvent`. This is the right primitive for in-process plugin IPC.

**Verdict.** **Named pipes for cross-process; shared-memory + Win32 events for in-process.**

**Confidence.** High. **Rank.** ★★★

---

## D-105 — macOS IPC

**Decision.** Mach ports, Unix domain sockets, or both?

**Options.** Mach ports only; UDS only; Mach ports for low-latency, UDS fallback.

**Deep dive.**

Mach ports are macOS's native IPC primitive, with the lowest cross-process latency on the platform. The API is finicky (capabilities, ports rights, ports sets). UDS is portable and good enough for most messages.

The pattern: use Mach ports for the high-frequency host↔plugin channel; UDS for everything else (control plane, logging, etc.). Carbon should provide a thin abstraction layer that selects per platform.

**Verdict.** **Mach ports for hot paths, UDS otherwise.**

**Confidence.** Medium. **Rank.** ★★★

---

## D-106 — Capability tokens vs string ops

**Decision.** Are operations identified by integer tokens or strings?

**Options.** String names ("plugin.foo"); numeric tokens (registered at boot); both.

**Deep dive.**

String names are the JS-friendly way: "plugin.openFile". Comparison is O(string length). Numeric tokens are integers: comparison is O(1), and they cannot be guessed by an attacker who only sees the wire.

The right pattern is to use strings at the developer-facing API, register them once per realm at boot to a numeric token table, then use tokens on the wire and inside the host's capability check. This combines ergonomics with perf and security.

**Verdict.** **Numeric tokens, registered at boot; strings only at the public API.**

**Confidence.** High. **Rank.** ★★★

---

## D-107 — Backpressure

**Decision.** How does the IPC channel handle a slow consumer?

**Options.** Unbounded queue; bounded queue with block; bounded queue with shed-oldest; bounded queue with error.

**Deep dive.**

Unbounded queues are a DoS amplifier: a slow consumer leads to memory growth that crashes the producer. Bounded with block is correct but couples producer and consumer in liveness terms.

Bounded with shed-oldest is the right pattern for telemetry and best-effort signals. Bounded with error is the right pattern for request-response (the caller learns immediately).

The framework offers all three; channels declare which they want.

**Verdict.** **Bounded by default; per-channel choice between block/shed/error; telemetry tracks shed.**

**Confidence.** Medium. **Rank.** ★★

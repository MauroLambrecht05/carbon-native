# 14 - Worker and Thread Isolation

## What it is

Carbon's DSL has a `worker fn` construct: code that runs on the
engine's worker pool, off the UI thread. The boundary is enforced
at build time (the Babel pipeline emits a UI-side proxy and an
engine-side function). This document treats that boundary as a
security boundary as well as a performance one.

It also covers the broader question: when should multi-threading
inside the host be a security boundary, and what does isolation
mean inside one process address space.

## Threat model

- **Buggy worker**: a worker that crashes or runs forever should not
  take down the UI thread or other workers.
- **Compromised worker**: a worker has reached arbitrary write
  through `unsafe` code or FFI. Goal: scribble on UI-thread state,
  read another worker's secrets.
- **Race attacker**: timing-based side channels through shared
  memory.
- **Re-entrancy attacker**: a worker callback that calls back into
  the host with crafted args, hoping to hit a state machine in an
  unexpected state.

## Why it changes the landscape

WebWorkers in browsers communicate by structured-clone message
passing; no shared state, no shared memory by default (SAB is
opt-in). That is the right shape. Most native frameworks expose
threading with shared mutable memory and a mutex-based discipline,
which is fast and dangerous.

Carbon's `worker fn` already enforces a message-passing boundary at
the DSL level; the engine should enforce it at runtime too.

## Implementation in Carbon

### Per-worker realm

Each worker gets its own QuickJS realm with the hardened defaults
from `05-js-engine-hardening.md`. The realm has its own primordials,
its own globalThis, its own memory limit. A worker cannot read
another worker's heap directly because they do not share the realm.

### Message passing only

The proxy/worker boundary moves arguments and return values through
the same MessagePack-framed channel as the IPC layer. The runtime
does not transfer references; it copies. Arguments above a size
threshold (e.g. 1 MB) are passed via shared-memory handles that the
host owns - the worker sees a handle, the data is in the host's
arena.

Deviations from copy-only:

- Typed arrays can be transferred (ownership moves; the source side
  loses access). Implement as a handle id + shared mmap; the host
  unmaps from the source on transfer.
- Capability handles (`fs.read`, `net.http`) are passed by id; the
  worker's per-realm handle table is updated; the source's is not
  (transfer) or both (clone).

### Scheduler-level isolation

The worker pool is a tokio runtime with bounded concurrency. Each
worker task has a deadline and a memory budget; over-budget tasks
are cancelled with a `Timeout` reply and a telemetry event.

Critical: cancellation must not leave shared resources in an
inconsistent state. Use cancellation-safe primitives:

- No naked locks across `await` points.
- No drop side effects that depend on async unwinding.
- The worker cleanup runs in a `Drop` impl that does not allocate.

### Shared memory regions

When shared memory is used (transfers, decode buffers), the regions
are:

- mmap'd anonymous (or `memfd_create` on Linux for transfer between
  processes in tier 2+).
- Sized at allocation; `mremap` only by the host.
- Bounded; no unlimited expansion.
- Cleared (memset to zero or zeroize) on release for sensitive
  buffers.

Forbid `MAP_SHARED` to a backing file unless the capability handle
explicitly authorises it.

### Re-entrancy

A worker that calls back into the host (via a capability handle)
must not cause the host to re-enter on the same lock. Two patterns:

1. The host's API surface is reentrant-safe: every API takes its own
   lock; no nested locks across API calls.
2. The host's API surface forbids re-entrancy: a worker call from
   inside an API call returns `Error::Reentrancy`.

Pick option 1 for the public surface; option 2 for high-stakes
state machines (the security ledger, the capability table).

### Stack and memory limits

Each worker has:

- Bounded stack (rust thread stack size, typically 2 MB; tune up
  for deep callees, never down).
- Bounded JS heap (per-realm `JS_SetMemoryLimit`).
- Deadline (tokio cancel token tied to a timer).
- Concurrency limit (the worker pool's permits).

A misbehaving worker hits the limit before it reaches a state where
it can affect others.

### Crash isolation in tier 2+

In an out-of-process plugin, "worker" is just a tokio task in the
plugin process. Plugin process crash = host detects and respawns.
In tier 0/1, a worker panic is caught by the host's panic handler
and converted to a `Reply` with an error; the worker thread itself
recovers. Forbid `std::process::abort` in worker code (deny by
clippy lint).

### Side channels across workers

Spectre / Meltdown style: a worker's timing on a cache line can leak
data from another worker if both share an L3 cache. Most relevant
when the workers run in parallel on the same CCX/cluster. Mitigation:

- Pin a tier 2+ plugin's worker pool to a different CPU set than the
  host's UI thread.
- Use `mds_clear` (Linux) before context switches; the kernel does
  this when MDS mitigations are enabled.
- For workers handling sensitive material (key derivation, password
  hashing), run on the same physical core as the source thread to
  avoid cross-core cache sharing - or, more practically, do not
  cross threads with secrets.

### Logging and tracing

Worker output goes through the host's tracing bridge. The bridge
must not block the worker if the UI side is busy reading; use a
bounded mpsc with drop-oldest for log records. Sensitive payloads
never enter the trace; the bridge enforces a tag-based filter.

## Costs

- Per-realm overhead: 1-2 MB.
- Message-passing overhead: copy cost vs shared-mem; bounded by the
  threshold above.
- Cancellation safety: dev complexity; a clippy lint catches naked
  locks across await.

## Failure modes

- A worker holds a shared-memory handle past its deadline; the
  caller times out and reuses the handle for another worker.
  Mitigation: per-handle generation counter; reuse increments
  generation; stale-generation use is rejected.
- A worker callback re-enters a host state machine in an unexpected
  state. Mitigation: state machines explicit, transitions verified.
- A worker's drop runs allocating code under panic, causing a
  double-fault. Mitigation: `#[no_panic]`-style discipline, audit
  Drop impls.
- A worker leaks a capability handle out of its realm. Mitigation:
  every handle carries a realm id; cross-realm use is rejected.

## Prior art

- *Web Workers and dedicated workers* - the message-passing model.
- *Erlang actors* - share nothing, mailbox per process. The shape
  Carbon's worker fn approximates.
- *Rust async + tokio LocalSet* - the runtime substrate.
- *Chromium's task scheduler* - production reference for prioritised
  per-thread queues.
- *Fuchsia's component model* - actor-style with capability handles.
- *L4 / seL4 IPC* - the kernel-level model; useful conceptual
  reference.
- *Erlang's fail-fast philosophy* - "let it crash" as a safety
  property in long-running systems.

## Concrete recommendations

1. Per-worker realm; never share a realm across workers.
2. Message-passing only; transfers via host-owned handles.
3. Deadlines, memory caps, and concurrency limits enforced at the
   scheduler.
4. Cancellation-safe API; clippy lint for locks across `await`.
5. CPU affinity to keep tier 2+ plugin work off the UI core.

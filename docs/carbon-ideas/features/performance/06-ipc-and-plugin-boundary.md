# 06 — IPC and the Plugin Boundary

## What "IPC" means in Carbon

The SDK README states plugins are loaded as shared libraries via a
stable C ABI; the IPC `docs/03-ipc-protocol.md` is referenced as
defining a wire format (MessagePack with framing). This file argues
that **for in-process plugins the wire format is the wrong abstraction
to optimize, and for out-of-process plugins the wire format choice is
small compared to the transport choice.**

There are three plausible plugin boundaries Carbon must consider:

1. **In-process direct call.** The plugin is a dylib loaded into the
   engine. A "command" is a function call. Cost: a few cycles +
   argument conversion.
2. **In-process worker thread.** The plugin runs on a dedicated
   thread; the engine calls via a queue. Cost: enqueue/dequeue +
   thread sync (~1µs).
3. **Out-of-process.** The plugin runs in a separate process for
   isolation. Cost: kernel boundary or shared-memory ring (~1–10µs).

The SDK already commits to option 1 (and worker is described in
chapter 03). Out-of-process is a deferred consideration. This chapter
covers the cost ranges and what each transport buys.

## The transports

| Transport | Latency (1-way) | Throughput | Setup | OS |
|---|---|---|---|---|
| Direct fn call | <10ns | full memory bandwidth | trivial | any |
| In-process channel (`crossbeam`) | ~50–200ns | very high | trivial | any |
| Shared mem ring buffer (SPSC) | ~50–500ns | very high | medium | any |
| Unix domain socket | ~5µs | ~1GB/s | low | Linux/macOS |
| Named pipe (Windows) | ~5µs | ~500MB/s | low | Windows |
| Mach port | ~5µs | bounded by message size | low | macOS only |
| io_uring rings (cross-process) | ~2µs | very high | medium | Linux 5.10+ |
| TCP loopback | ~50µs | ~10GB/s | low | any |
| QUIC loopback | ~100µs | similar | medium | any |

In-process direct call is 50–500× faster than any cross-process IPC.
Therefore: **keep the default in-process. Move to cross-process only
when isolation requirements demand it (untrusted plugins, crash
isolation).**

## Shared memory rings — the right design when crossing processes

For a high-throughput, low-latency cross-process boundary, the right
shape is:

1. A **shared memory region** mmap'd by both processes.
2. A **single-producer-single-consumer** ring buffer per direction
   (so two rings: app→plugin and plugin→app).
3. **Cache-line-padded head/tail** indices to avoid false sharing.
4. **Atomic-acquire/release** ordering for the indices; no lock.
5. A small **eventfd / Mach port / NamedEvent** for wakeup when the
   reader is sleeping.

This pattern is well-documented (LMAX Disruptor, Aeron, Chronicle
Queue, NVMe). Latency: 50–500ns for the queue itself; total system
latency is dominated by wakeup syscall (~1–5µs) when the reader was
asleep.

Rust crates: `rtrb` (SPSC), `crossbeam-deque` (work-stealing), or
roll-your-own — the shape is small. For shared memory across
processes: `shared_memory` crate or raw `mmap`.

Carbon should use this only if/when out-of-process plugins are needed.

## Serialization — the actual benchmark

For in-process, the right answer is "no serialization, share the
struct". For cross-process, you need a wire format. The contenders:

| Format | Encode (ns/op) | Decode (ns/op) | Size vs JSON | Schema | Zero-copy decode |
|---|---|---|---|---|---|
| **JSON** (serde) | 1000+ | 1500+ | 1.0 (baseline, large) | optional | no |
| **MessagePack** (rmp-serde) | 200–500 | 300–800 | ~0.6 | optional | no |
| **bincode** | 50–150 | 50–200 | ~0.4 | derived | no |
| **postcard** | 50–150 | 50–200 | ~0.35 | derived | no |
| **rkyv** | 30–80 | <10 (just cast) | 0.5–0.8 | yes | yes |
| **FlatBuffers** | 80–200 | <10 (cast) | 0.5–0.8 | required | yes |
| **Cap'n Proto** | 50–200 | <10 (cast) | 0.4–0.6 | required | yes |
| **Protobuf** | 200–500 | 300–800 | 0.4–0.6 | required | no |

Notes:

- **rkyv, FlatBuffers, Cap'n Proto** are zero-copy formats: the on-
  disk/on-wire layout is the in-memory layout. Decode is a pointer
  cast. Brilliant for big read-heavy structures.
- **postcard, bincode** are dense and fast for serialize, but require
  a full traversal to decode.
- **MessagePack** is the schemaless winner; chosen by Carbon's spec.
- **JSON** is here to remind you it should never be on a hot path.

Recommendation for Carbon:

- **In-process (today):** no serialization. Pass `&T` and let
  monomorphization handle it.
- **Cross-process command frames (future):** **rkyv**. Zero-copy
  decode, Rust-native ergonomics, derives from struct definitions,
  no schema language to maintain.
- **Public/external wire format (telemetry, dev tools):** keep
  MessagePack. Schemaless, language-agnostic, fine.

The current spec calls for MessagePack on the IPC. Reconsider when
out-of-process becomes real; in-process should not pay this tax at
all.

## Stable C ABI — what it costs and what it doesn't

The SDK loads plugins via `dlopen`/`LoadLibraryW` and resolves a
single export symbol. Calling that symbol invokes a C-ABI function.

Costs:

- **Argument passing follows the platform calling convention** —
  System V on Linux/macOS x86, Windows x64 on Windows, AAPCS64 on
  ARM. This is the same convention used by every C library; it's
  free.
- **No name mangling on the boundary.** `extern "C"` in Rust.
- **No exceptions across the boundary.** Rust panics must not cross.
  Catch with `std::panic::catch_unwind`.
- **No generics across the boundary.** Monomorphize on the host side
  or use type erasure.
- **No layout guarantees on Rust types.** `#[repr(C)]` on every
  shared struct.

Performance: a properly designed C-ABI call is **as fast as an
intra-process Rust call**. There is no boundary tax at the
instruction level.

The taxes that *can* show up:

1. **PLT / GOT indirection** for cross-library calls — adds a
   memory load per call, ~1–2 cycles steady state. Mostly invisible.
2. **Argument marshalling** if you convert `String` ↔ `*const c_char`
   per call. Solve by passing `&str` as `(ptr, len)` — already
   one of the C-ABI conventions.
3. **Reference-counted handles** — the SDK uses these. Each crossing
   does an `Arc::clone` and a `Drop`. Two atomic ops per call.

For Carbon: keep the SDK as-is. The boundary is fine.

## Calling conventions — concrete differences

| Calling convention | Args in regs | Stack alignment | Return regs |
|---|---|---|---|
| **System V x86-64** (Linux, macOS) | RDI, RSI, RDX, RCX, R8, R9 (int); XMM0-7 (float) | 16B before call | RAX, RDX |
| **Windows x64** | RCX, RDX, R8, R9 (int); XMM0-3 (float) | 16B; 32B home space | RAX |
| **AAPCS64** (ARM64) | X0-X7 (int); V0-V7 (float) | 16B | X0-X7 |

You will not write to these directly. Rust handles it. But know the
shape, because:

- A plugin command with > 6 integer args **starts spilling to stack**
  on x86-64. Cost: a couple of stores. Keep argument lists short or
  pass an args struct.
- The Windows x64 "home space" — 32 bytes of stack reserved for the
  callee — means every call has stack overhead. Same shape on every
  call; trust the optimizer.
- Float and int args use separate register banks; mixing widely is
  cheap.

Carbon style: each plugin command takes one argument — a `&Cmd` —
defined by the plugin's TOML manifest. Code-generated. Avoids any
register-pressure surprises.

## Threading models for plugins

The SDK supports three modes; this matrix gives the latency vs
isolation tradeoff:

| Model | Latency | Isolation | Concurrency |
|---|---|---|---|
| Direct in-process | <100ns | none | host's thread |
| In-process worker | ~1–5µs | thread-local | one per plugin |
| Out-of-process worker | ~5–50µs | full | per process |

The DSL's `worker fn` already addresses option 2; the SDK's plugin
threading docs (referenced in `docs/06-threading.md`) define which
plugin functions are required to be Send/Sync.

For Carbon's hot path:

- **Default: direct in-process call** for trivial plugin commands.
- **`worker fn` for compute-heavy commands** that would block the UI
  thread.
- **Out-of-process for untrusted plugins.** Capability boundary plus
  process boundary plus crash isolation. Worth the 10–50µs.

## Handle passing — the elegant alternative to deep copies

The DSL's `using fh = plugin.openFile(p)` pattern returns a **handle**
— a small integer or pointer — that names a Rust-side resource. The
handle is reference-counted. JS holds a tagged value pointing to the
Rust `Arc<T>`; drops decrement; final drop calls the Rust destructor.

This is **the right pattern for crossing the boundary with large data**
because:

- The data never crosses; only a handle does. Handles are 4–8 bytes.
- Lifetime is automatic (TC39 explicit-resource-management).
- Handles can be passed to workers without serialization.

For Carbon's IPC:

- **Plugin returns a `Handle<Buffer>` instead of a `Vec<u8>`.**
- **JS code reads via `handle.read(offset, len)` into a TypedArray**
  it owns. The crossing copies once, into a buffer JS already has,
  rather than allocating and crossing twice.
- **Workers receive handles**, not buffers. The worker reads from the
  handle directly.

## Capability tables and FFI dispatch

A plugin exports N commands. JS calls `plugin.foo()`. The lookup goes:

1. JS resolves `plugin.foo` to a tagged value containing
   (plugin-id, command-id, arg-converter-fn).
2. Bridge enters Rust.
3. Rust looks up `(plugin-id, command-id)` in a table.
4. Table is `Vec<Vec<fn(&Cmd) -> Reply>>`. O(1).
5. Permission check (capability gate).
6. Invocation.

The capability gate must be very fast — every native call goes
through it. Implementation:

- **Bitset of allowed capabilities per realm.** Constructed at
  realm-startup. 1 bit per capability. Lookup: load + bit-test, ~1ns.
- **Capability ID is a `u32` interned at build time** (already in
  manifest).

The cost of the capability gate should be <2ns per call.

## COW and large-data passing

When a plugin returns a large structure (e.g., a screenshot), there
are three options:

1. **Copy into JS-allocated buffer.** Honest, predictable, slow for
   big data.
2. **Hand a handle; JS reads on demand.** No copy unless read.
3. **Copy-on-write via the OS.** `mmap` + `MAP_PRIVATE` lets the
   kernel share pages until written.

Option 3 is a real choice when:

- Data is large (>1MB).
- Often read but rarely written.
- Both producer and consumer can deal with mmap.

For Carbon: option 2 is the default (handles + lazy read).
Option 3 is exotic and only relevant for image/video plugins.

## Cross-process IPC if Carbon goes there

The shape of an out-of-process plugin host:

1. **Engine spawns a sandboxed process** with a passed-in shared-mem
   FD and capability set.
2. **Two SPSC ring buffers** in shared memory: command and reply.
3. **eventfd / NamedEvent / Mach semaphore** for wakeup.
4. **Plugin process** reads commands, dispatches to plugin code,
   writes replies.

Latency budget cross-process per call: 1–5µs. Acceptable for "open
a file" commands; not acceptable for per-frame rendering plugins.
Therefore: per-frame plugins must be in-process; "service" plugins
can be out.

This is roughly the Chrome/Electron model done right (no ~50ms IPC
round-trips, just shared mem + futex).

## Cancellation and back-pressure

Both are easy to forget; both bite.

**Cancellation.** A long-running plugin command should accept a
`CancellationToken`. JS-side: when the calling closure goes out of
scope, the token is signaled. Plugin polls and exits. Without this,
a worker can keep computing for an unbounded time after its output
is no longer needed.

**Back-pressure.** When the plugin produces faster than the consumer
drains, the queue grows unbounded. Ring buffers naturally bound
themselves; the producer must do something on full. Options:

- **Block** — producer waits. Wrong for UI-thread producers.
- **Drop oldest** — fine for telemetry / log streams.
- **Drop newest** — fine for "latest value" patterns.
- **Coalesce** — keep only the latest value per signal id. Right
  pattern for plugin signals.

The scheduler roadmap (01.A) already mentions this; the choice is
**coalesce by signal id** — a `HashMap<SignalId, LatestValue>`
draining at frame start. Solves both back-pressure and update-storm
problems.

## Recommendations, ranked

1. **In-process direct call as the default. Don't add IPC where a
   function call works.** This is already the design; ratify it.
2. **Tag plugin command IDs as `u32` enums; dispatch via flat
   array.** O(1), branch-predictable, no hashtable. Effort: S.
3. **Capability bitset, not hashmap.** Effort: trivial.
4. **Replace MessagePack with rkyv** *for in-process command
   payloads if you're going to serialize at all*. (The cleanest
   answer is "don't serialize in-process".) Effort: M.
5. **Handles for any large return value.** Already in spec; enforce.
   Effort: ongoing.
6. **Coalesce-by-signal-id back-pressure on plugin event queues.**
   Effort: M.
7. **Cross-process plugin support deferred** until a real
   isolation use case shows up. Effort: L when needed.

What to defer:

- A custom binary protocol on top of MessagePack. Use rkyv if you
  need fast.
- Custom shared-memory ring impl. Use `rtrb` + shared_memory.
- gRPC for plugin RPC. Wrong tool.

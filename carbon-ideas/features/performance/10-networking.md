# 10 — Networking

> The packet you send is six layers of abstraction away from the wire.
> Every layer adds a buffer, a copy, a syscall, or a queue. The fastest
> network code knows where each layer's overhead actually lives, and
> arranges to skip the ones that don't pay rent.

## The wall budget for a real network call

A round trip on a fibre LAN is ~0.3 ms. A round trip across a continent
is 60–80 ms. A round trip across an ocean is 100–200 ms. Within those
numbers, the cost of getting a packet from `userspace.write()` to
`NIC.send()` on Linux is roughly:

| Step | Cost (typical) |
|---|---|
| Userspace write to kernel buffer | ~0.5 µs |
| TCP/IP stack processing | 1–3 µs |
| qdisc / TC traffic shaping | ~1 µs |
| Driver enqueue to NIC ring | 0.5–1 µs |
| NIC DMA + wire | 50 ns + propagation |
| Receiver mirror of all the above | matching |

So the *kernel cost* of a round trip is 5–15 µs. Everything else is
either the speed of light (irreducible) or your protocol stack.

For a desktop app this means: the 0.3 ms LAN round trip is dominated
by your HTTP stack's parser, header allocation, and async wakeup
costs, not by the network. Make those cheap.

## TCP vs QUIC

QUIC (HTTP/3) wins on three axes that matter for an app shell:

1. **0-RTT and 1-RTT handshake**. TCP+TLS 1.3 is 1-RTT for resumed and
   2-RTT for fresh; QUIC is 1-RTT fresh and 0-RTT resumed. On a 100 ms
   transcontinental link this saves up to 100 ms on every cold connection.
2. **Multiplexing without head-of-line blocking**. HTTP/2 multiplexes
   streams over one TCP connection, but a single dropped packet stalls
   *all* streams on that TCP socket. QUIC multiplexes at the transport
   level; one stream's loss does not block another.
3. **Connection migration**. A QUIC connection survives an IP change
   (Wi-Fi → cellular). The user moves between networks without dropped
   in-flight requests.

QUIC costs:

- CPU: 2–3× the per-byte cost of TCP+TLS in current implementations,
  because the OS does not yet do segmentation offload for QUIC the way
  it does for TCP (GSO and GRO). This is closing on Linux 6.x with
  `UDP_SEGMENT` GSO and `udp_gro_enabled`.
- Userspace: kernel TCP is mature; QUIC is in user space (in `quinn`,
  `quiche`, `s2n-quic`). More code under your control, also more code
  on your hot path.
- Middlebox compatibility: still imperfect on hostile corporate
  networks. Always have a TCP fallback.

**Verdict**: enable QUIC by default for app↔server channels you
control; TCP+TLS for anything you don't (third-party APIs). Use the
`hyper` + `h3` stack; it shares connection pooling with HTTP/2.

## TLS 1.3, ECH, and 0-RTT

TLS 1.3 is non-negotiable. Ban 1.2 and below in production code. Use
`rustls` over `native-tls` and `openssl`:

| Aspect | rustls | native-tls | openssl |
|---|---|---|---|
| Memory safety | Pure Rust | Wraps SChannel/SecureTransport/openssl | C, large CVE history |
| Audit surface | ~30 KLOC | ~30 KLOC + platform | ~500 KLOC |
| Performance (steady-state) | 90–95% of openssl | varies | Reference |
| Handshake CPU | Comparable | Comparable | Reference |
| Binary size cost | ~700 KB | ~50 KB (uses platform) | ~3 MB |
| Cert store | Bundled or platform | Always platform | Bundled or platform |
| Recommendation | Use this | Acceptable on macOS | Avoid |

ECH (Encrypted Client Hello) hides the SNI from on-path observers.
Support is rolling out on Cloudflare and Google front-ends. Enable in
`rustls` 0.23+ when both ends support it; the cost is one additional
public key per connection (~1 µs) and a ~1 KB CHLO size increase.

0-RTT data: TLS 1.3 lets you send application data with the resumption
handshake. Two caveats:

1. **Replay risk**: 0-RTT data is replayable by an on-path observer who
   sees the resumption ticket. Never use for non-idempotent operations.
   Fence with idempotency keys at the application layer.
2. **Server forward-secrecy gap**: the resumption ticket key compromises
   the 0-RTT data if leaked. Rotate ticket keys hourly.

Use 0-RTT for cache-validation GETs (asset CDN). Disable for everything
else.

## Session resumption and TFO

TLS session resumption (PSK in TLS 1.3) eliminates the asymmetric
handshake on the second connection. Enable it. Resumption tickets stick
around for 24 h by default in `rustls`; tune down to 1 h for
forward-secrecy-sensitive endpoints.

TCP Fast Open (TFO) is conceptually parallel to 0-RTT at the transport
layer: data piggybacks on the SYN. Practically dead on the modern
internet because middleboxes mangle it. Don't bother.

## DNS

`getaddrinfo` is a synchronous, blocking syscall that hangs your thread
on a misbehaving resolver. Three problems:

1. **Blocking**: a hung resolver freezes the calling thread. In a
   tokio runtime with one worker per core, a single bad resolver call
   wedges 1/N of your concurrency.
2. **No control**: you cannot specify a resolver, prefer DoH, or set
   timeouts shorter than the system default (5 s typical).
3. **No concurrency**: cannot interleave A and AAAA lookups.

Replace with `hickory-dns` (the renamed `trust-dns`):

- Pure async, integrates with tokio.
- Implements RFC 8484 (DoH) and RFC 7858 (DoT).
- Implements RFC 8305 (Happy Eyeballs v2): parallel A and AAAA, prefer
  the first connection that succeeds.
- Local cache with TTL respect; saves ~5 ms per repeated resolution.

The cost: ~150 KB binary size, an extra dep with its own audit. Worth
it.

## Happy Eyeballs

When a host has both A (IPv4) and AAAA (IPv6) records, you have a
choice. The naive choice (sequential, IPv6 first) costs you 1 RTT
when IPv6 is broken on the user's network — common on home Wi-Fi.

Happy Eyeballs v2 (RFC 8305): start the IPv6 connection, wait 50 ms,
start IPv4 in parallel, take whichever connects first. The 50 ms
"resolution delay" matches the typical handshake time difference and
prevents IPv4 from preempting good IPv6.

`hyper`'s built-in connector does this. Verify it on your hot
endpoints; the parameter is `set_resolver_delay` in some libraries.

## Socket knobs that matter

| Option | What it does | When to set |
|---|---|---|
| `TCP_NODELAY` | Disable Nagle's algorithm | Always for app traffic; Nagle conflicts with Delayed ACK and adds 40 ms latency |
| `TCP_QUICKACK` (Linux) | Disable delayed ACK | Latency-sensitive ack paths; rare on app code |
| `SO_REUSEADDR` | Reuse address in TIME_WAIT | Server sockets; not needed on clients |
| `SO_REUSEPORT` | Multiple sockets on same port | Multi-threaded server accept; not on clients |
| `TCP_USER_TIMEOUT` | Application-level retransmit limit | Server keep-alive enforcement |
| `SO_KEEPALIVE` + `TCP_KEEPIDLE` | Detect dead peers | Long-lived connections; tune to 60 s |
| `IP_TOS` (DSCP) | Traffic class | Real-time / interactive flagging on managed networks |
| `SO_INCOMING_CPU` (Linux) | Prefer CPU for accept | Server NUMA pinning |
| `TCP_CONGESTION` (Linux) | Choose CC algorithm | `bbr` for bulk; `cubic` is the kernel default |

For a desktop app: set `TCP_NODELAY` everywhere, `SO_KEEPALIVE` with
60 s idle, leave the rest at defaults.

## Nagle vs Delayed ACK: the 40 ms tax

The classic interaction. With Nagle on, your stack delays small writes
until either an ACK arrives or `MIN(MSS bytes, 200 ms timeout)`.
Delayed ACK on the receiver waits up to 40 ms before acking small
segments. Combine them: a small write waits for an ACK that's been
delayed, while the ACK is delayed waiting for data to piggyback.
Result: a 40–200 ms latency spike on every small request.

`TCP_NODELAY` kills Nagle on the sender. It is the right default for
any interactive protocol. The cost (more small packets) is irrelevant
on modern networks.

## Congestion control

Linux defaults to CUBIC. Recent kernels include BBR (Google) and BBRv2.
The choice matters for bulk transfers:

- **CUBIC**: loss-based. Backs off on packet drops. Performs poorly on
  paths with random loss (cellular, satellite).
- **BBR**: model-based. Estimates bandwidth-delay product, paces sends
  to match. Up to 2–4× higher throughput on lossy paths.
- **BBRv2**: more conservative; coexists better with CUBIC flows.

`setsockopt(TCP_CONGESTION, "bbr")` requires `CAP_NET_ADMIN` on Linux,
so a desktop app doesn't easily change it. The user's kernel default
applies. Document the recommendation; that's all you can do.

For QUIC, congestion control is in user space; `quinn` ships BBR.

## Connection pooling

A new connection costs 2 RTTs (TCP + TLS 1.3 fresh) or 1 RTT (resumed).
Pool aggressively. Default pool size in `reqwest`/`hyper` is "unlimited
per host"; in practice 2–6 is enough for an app shell. Per-host idle
timeout: 90 s on most CDNs, set the client's idle timeout to 60 s to
preempt server-side closure.

The cost of *not* pooling is one full handshake per request. A 4 KB
GET to a CDN takes 0.4 ms reused vs 80 ms fresh on a transatlantic
link.

## App-level protocols: WebSockets vs SSE vs gRPC streaming

| Protocol | Direction | Framing | Backpressure | Notes |
|---|---|---|---|---|
| WebSocket | Bidirectional | Per-message | Limited (TCP only) | Mature; ubiquitous proxy support |
| Server-Sent Events | Server→client | Newline-delimited | Limited | Simple; reconnect built in; HTTP/1.1 friendly |
| gRPC streaming | Bidirectional | Protobuf framing | Per-stream flow control | HTTP/2 only; clean streams |
| QUIC streams | Bidirectional | Application-defined | Per-stream | Modern; needs HTTP/3 |

For most app↔server use cases: gRPC streaming over HTTP/2 (or HTTP/3)
gives you the cleanest semantics — typed messages, real backpressure,
multiplexed streams. WebSocket is the lowest-friction choice if you
don't want to deploy gRPC infrastructure.

## Loopback fastpath

Local network calls (the app talks to a local sidecar) shouldn't go
through TCP. Options:

- **AF_UNIX** stream sockets: zero packet overhead, zero TCP/IP
  processing, ~3× faster than TCP loopback for small messages.
- **Memory-mapped ringbuffer**: zero syscalls per message after setup.
  Covered in `06-ipc-and-plugin-boundary.md`.
- **AF_UNIX seqpacket** on Linux: message boundaries preserved,
  similar perf to stream.

Default Carbon's local-server channel to AF_UNIX, fall back to
loopback TCP only when crossing a containerization boundary.

## Concrete recommendations for Carbon

| Decision | Recommendation | Rationale |
|---|---|---|
| TLS library | `rustls` | Memory safety, smaller surface, equal perf |
| TLS minimum version | 1.3 | Refuse 1.2 in prod |
| HTTP/2 vs 3 | Both, prefer 3 to known-good origins | QUIC wins where it works |
| 0-RTT | Idempotent only, never default | Replay risk |
| DNS | hickory-dns + DoH for sensitive | Async + control |
| TCP_NODELAY | Always | Avoid Nagle/Delayed-ACK tax |
| Connection pooling | 4 per host, 60 s idle | Balanced |
| Local IPC | AF_UNIX | TCP overhead is unnecessary |
| Cert pinning | Operator endpoints only | OS root for third-party |

Cold-start budget: a fresh app launch that needs to call home should
budget ≤ 200 ms for connection + first byte on a typical broadband
connection. With QUIC + resumption + DoH cache, this is achievable;
with naive TCP+TLS+getaddrinfo it's typically 500–800 ms.

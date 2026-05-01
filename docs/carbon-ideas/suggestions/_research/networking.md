# Networking, IPC, and Data Interchange Languages & DSLs — Research Dump

---

## 1. General-Purpose Languages with Networking Strengths

### Go
- **Strong at**: Concurrent networked services with goroutines + channels.
- **Superpower**: `net/http`, `net`, and the goroutine scheduler make a 10k-connection server idiomatic in ~30 LOC; `context.Context` cancellation propagation is the cleanest in any mainstream language.
- **Tauri-fit**: Strong candidate for a *sidecar* binary or sync server that the Rust shell spawns; less natural as the in-process backend itself. Good for a cloud-side companion.
- **Maturity**: Battle-tested.
- **Home**: https://go.dev

### Erlang / OTP
- **Strong at**: Massively concurrent, fault-tolerant distributed systems.
- **Superpower**: Preemptive lightweight processes + supervision trees + transparent distribution (`gen_server`, `:net_kernel`). "Let it crash" + hot code reload is unmatched for 9-nines uptime.
- **Tauri-fit**: Overkill for in-process IPC, but the *actor + supervision* mental model should inspire the plugin/sandbox layer. Could host the sync/relay backend.
- **Maturity**: Battle-tested (WhatsApp, Discord chat, Ericsson telecom).
- **Home**: https://www.erlang.org

### Elixir
- **Strong at**: Erlang's runtime with modern syntax + Phoenix LiveView for realtime web.
- **Superpower**: Phoenix Channels and PubSub scale to 2M+ concurrent websockets per node with trivial code; LiveView already solves the "server-pushed UI" problem.
- **Tauri-fit**: Excellent reference design for the IPC bridge — LiveView's diff-over-websocket protocol is essentially what a Tauri app does between Rust and webview.
- **Maturity**: Battle-tested.
- **Home**: https://elixir-lang.org

### Rust async ecosystem (Tokio / async-std / smol / Glommio)
- **Strong at**: Zero-cost async I/O with memory safety.
- **Superpower**: Tokio + Tower + Hyper + Axum stack gives you composable middleware with no GC and no data races; `io_uring` via Glommio for thread-per-core.
- **Tauri-fit**: This *is* the backend. Tokio for the async runtime, Tower for layered IPC middleware, Hyper for any HTTP/3 sync endpoints.
- **Maturity**: Battle-tested (AWS Firecracker, Cloudflare, Discord).
- **Home**: https://tokio.rs

### Pony
- **Strong at**: Data-race-free actor concurrency with capabilities-secure types.
- **Superpower**: Reference capabilities (`iso`, `val`, `ref`, `box`, `tag`, `trn`) statically prove no data races without locks; per-actor GC means no stop-the-world.
- **Tauri-fit**: Inspirational only — its capability model is a great blueprint for *plugin sandboxing* (which permissions a plugin actor can hold).
- **Maturity**: Emerging / niche-production.
- **Home**: https://www.ponylang.io

### Gleam
- **Strong at**: Statically typed functional language on the BEAM (Erlang VM).
- **Superpower**: Brings ML-style types + exhaustive pattern matching to OTP — type-safe `gen_server`s.
- **Tauri-fit**: Could power a typed sync/relay backend; not for in-process Rust-side work.
- **Maturity**: Emerging (1.0 in 2024).
- **Home**: https://gleam.run

### Zig
- **Strong at**: Low-level systems with explicit allocators and async (currently in flux).
- **Superpower**: Comptime + manual memory + first-class C interop makes embedding into a Rust+native stack trivial.
- **Tauri-fit**: Plugin language option — a Zig plugin can expose a C ABI the Rust core loads.
- **Maturity**: Emerging.
- **Home**: https://ziglang.org

### Crystal
- **Strong at**: Ruby-like syntax compiled to native with fibers.
- **Superpower**: Channel-based concurrency (CSP) with type inference; fast compile-to-native HTTP servers.
- **Tauri-fit**: Sidecar option, similar niche to Go.
- **Maturity**: Emerging.
- **Home**: https://crystal-lang.org

---

## 2. IPC / Serialization IDLs

### Protocol Buffers (Protobuf)
- **Strong at**: Compact, schema-evolving binary serialization.
- **Superpower**: Field-tag-based forward/backward compatibility; ubiquitous codegen for ~25 languages; pairs natively with gRPC.
- **Tauri-fit**: Good IPC envelope between Rust core and external sidecars/plugins; overkill for Rust↔JS in-process where you don't need cross-language. Use prost in Rust.
- **Maturity**: Battle-tested.
- **Home**: https://protobuf.dev

### Cap'n Proto
- **Strong at**: Zero-copy serialization with a capability-based RPC layer.
- **Superpower**: "Infinitely faster" than Protobuf because there's no parse step — the wire format *is* the in-memory format. Promise pipelining lets you chain RPCs without round-trips.
- **Tauri-fit**: Excellent for the Rust↔plugin IPC boundary (capnp-rust is solid). Promise pipelining shines for nested IPC calls (frontend→backend→plugin).
- **Maturity**: Battle-tested (Cloudflare Workers runtime uses it heavily).
- **Home**: https://capnproto.org

### FlatBuffers
- **Strong at**: Zero-copy reads with mutable schemas.
- **Superpower**: Random-access reads without unpacking — designed for game engines and mobile where you can't afford to allocate.
- **Tauri-fit**: Great if the webview side uses WASM and you want to mmap large data blobs (search index, embeddings) shared with JS via SharedArrayBuffer.
- **Maturity**: Battle-tested.
- **Home**: https://flatbuffers.dev

### MessagePack (+ MessagePack Schema / msgpack-idl)
- **Strong at**: JSON-shaped data in a compact binary form.
- **Superpower**: Drop-in replacement for JSON with ~30-50% size reduction and no schema requirement (schemas optional).
- **Tauri-fit**: Sweet spot for Rust↔webview IPC — `rmp-serde` + `@msgpack/msgpack` JS lib. Faster than JSON, simpler than Protobuf.
- **Maturity**: Battle-tested.
- **Home**: https://msgpack.org

### Apache Thrift
- **Strong at**: Cross-language RPC framework (older sibling of gRPC).
- **Superpower**: Pluggable transports + protocols (binary/compact/JSON) in one IDL; built-in service definitions before gRPC existed.
- **Tauri-fit**: Mostly historical; gRPC or Cap'n Proto are better picks today.
- **Maturity**: Battle-tested but declining.
- **Home**: https://thrift.apache.org

### Bebop
- **Strong at**: Fastest-in-class schema-based binary serialization.
- **Superpower**: Benchmarks show it beats Protobuf/MessagePack on encode/decode in C#/TS/Rust; designed for browser↔server WebSocket payloads.
- **Tauri-fit**: Strong candidate for IPC envelope — TypeScript codegen is first-class, which matters for the webview side.
- **Maturity**: Emerging (Rainway uses it in production).
- **Home**: https://github.com/betwixt-labs/bebop

### Amazon Ion
- **Strong at**: Self-describing superset of JSON with binary + text forms.
- **Superpower**: Same data tree round-trips between human-readable and binary 1:1; rich type system (timestamps, decimals, symbols, blobs).
- **Tauri-fit**: Useful if your app stores user data and needs both a debuggable text form and a fast binary form (logs, snapshots).
- **Maturity**: Battle-tested (powers Amazon's internal services, QLDB).
- **Home**: https://amazon-ion.github.io/ion-docs/

### ASN.1
- **Strong at**: Rigorous binary schemas for telecom/crypto/auth standards.
- **Superpower**: 40+ years of tooling; powers X.509, LDAP, SNMP, 5G NR — if it must interop with telecom or crypto, it's ASN.1.
- **Tauri-fit**: Only relevant if you parse certs or telecom protocols. Use `rasn` (Rust).
- **Maturity**: Battle-tested.
- **Home**: https://www.itu.int/en/ITU-T/asn1

### JSON Schema
- **Strong at**: Validation DSL for JSON documents.
- **Superpower**: Universal — every language has a validator; can drive form generation, API validation, and documentation from one source.
- **Tauri-fit**: Use for plugin manifest validation, settings schemas, and IPC payload contracts when keeping JSON wire format.
- **Maturity**: Battle-tested.
- **Home**: https://json-schema.org

### Apache Avro
- **Strong at**: Schema-driven serialization for streaming/big data.
- **Superpower**: Schema travels *with* the data (or via Schema Registry); strong support for schema evolution in Kafka pipelines.
- **Tauri-fit**: Niche — only if your sync engine writes to Kafka/event-stream backends. Otherwise Protobuf wins.
- **Maturity**: Battle-tested.
- **Home**: https://avro.apache.org

### Borsh
- **Strong at**: Deterministic binary serialization (used by NEAR, Solana).
- **Superpower**: *Canonical* — same input always produces identical bytes, which matters for hashing, signing, blockchain.
- **Tauri-fit**: Use if your sync layer signs payloads (e.g., end-to-end encrypted notes app where each op is signed).
- **Maturity**: Battle-tested in crypto.
- **Home**: https://borsh.io

### CBOR (RFC 8949)
- **Strong at**: Compact binary JSON for constrained devices.
- **Superpower**: IETF-standardized; powers COSE (signing), CWT (tokens), WebAuthn payloads.
- **Tauri-fit**: Good for IoT/mobile-paired companion apps; `ciborium` in Rust.
- **Maturity**: Battle-tested.
- **Home**: https://cbor.io

---

## 3. Network Protocol DSLs

### P4
- **Strong at**: Programmable packet processing in switches/NICs.
- **Superpower**: One language describes parser, match-action tables, and deparser — compiles to ASIC, FPGA, or DPDK.
- **Tauri-fit**: Not directly applicable. Inspirational for designing a *declarative packet/message router* between webview and plugins.
- **Maturity**: Battle-tested in datacenter networking.
- **Home**: https://p4.org

### Wireshark Lua dissectors
- **Strong at**: Declarative wire-format parsing for protocol analysis.
- **Superpower**: Drop a `.lua` file in plugins dir and Wireshark renders your custom protocol in the GUI.
- **Tauri-fit**: Not direct. But if your IPC layer ships a Wireshark dissector for debugging, that's a real DX win.
- **Maturity**: Battle-tested.
- **Home**: https://wiki.wireshark.org/Lua

### Kaitai Struct
- **Strong at**: Declarative binary format parsers, multi-language codegen.
- **Superpower**: Write a YAML schema once, generate parsers for C++/Java/Python/Rust/Go/JS — and a hex-viewer tool out of the box.
- **Tauri-fit**: Useful if your app needs to read user file formats (PSDs, ROMs, PCAPs). Could also describe your IPC binary frame.
- **Maturity**: Battle-tested for reversing.
- **Home**: https://kaitai.io

### Hammer / Nail
- **Strong at**: Parser combinators for binary protocols with built-in safety.
- **Superpower**: Nail also generates the *encoder* from the same grammar, ensuring round-trip safety — eliminates whole classes of parser-differential bugs.
- **Tauri-fit**: Worth eyeing if your frame format has variable-length/typed fields you don't want to hand-parse in unsafe Rust.
- **Maturity**: Experimental / academic.
- **Home**: https://github.com/UpstandingHackers/hammer

### Scapy (Python)
- **Strong at**: Imperative DSL for crafting/sniffing arbitrary packets.
- **Superpower**: Compose protocols with `IP()/TCP()/Raw()` syntax; great for testing.
- **Tauri-fit**: Test harness for the IPC protocol — script malformed frames and confirm graceful handling.
- **Maturity**: Battle-tested.
- **Home**: https://scapy.net

---

## 4. API / Schema DSLs

### gRPC
- **Strong at**: Multi-language RPC over HTTP/2 with streaming.
- **Superpower**: Bidirectional streaming + deadlines + interceptors as a default; first-class support in every major language; tonic is excellent in Rust.
- **Tauri-fit**: Solid for sidecar↔Rust core IPC, especially with streaming endpoints. Not ideal for in-process Rust↔JS (use mpsc/channels).
- **Maturity**: Battle-tested.
- **Home**: https://grpc.io

### GraphQL SDL
- **Strong at**: Typed query DSL with client-driven field selection.
- **Superpower**: One round-trip fetches exactly the shape the UI needs; subscriptions push updates over websocket.
- **Tauri-fit**: Excellent IPC contract between Rust core and webview — the frontend asks for `user { name, posts(limit:5) { title } }` and the Rust resolver fetches just that. async-graphql in Rust is great.
- **Maturity**: Battle-tested.
- **Home**: https://graphql.org

### Smithy
- **Strong at**: AWS-grown protocol-agnostic IDL.
- **Superpower**: One model → REST + gRPC + Cap'n Proto codegen; rich constraint traits (`@length`, `@pattern`, `@range`).
- **Tauri-fit**: Good when you ship both an HTTP API *and* an IPC API and want them to stay in lockstep.
- **Maturity**: Battle-tested at AWS.
- **Home**: https://smithy.io

### OpenAPI (Swagger)
- **Strong at**: REST API description.
- **Superpower**: Universal tooling — codegen, mock servers, validation, doc UIs.
- **Tauri-fit**: Use only if your sync/cloud component exposes a REST API.
- **Maturity**: Battle-tested.
- **Home**: https://www.openapis.org

### Twirp
- **Strong at**: Simple Protobuf RPC over HTTP/1.1 + JSON.
- **Superpower**: gRPC's IDL minus HTTP/2 complexity; works through any HTTP proxy.
- **Tauri-fit**: Great for plugin↔core when you can't depend on HTTP/2 in the host environment.
- **Maturity**: Battle-tested (Twitch).
- **Home**: https://github.com/twitchtv/twirp

### AsyncAPI
- **Strong at**: Spec for event-driven/messaging APIs (Kafka, MQTT, WebSocket).
- **Superpower**: OpenAPI's sibling — describes channels, operations, and message schemas for pub/sub.
- **Tauri-fit**: Document your IPC pub/sub channels (e.g., `note.updated`, `sync.progress`) so plugins consume a typed stream.
- **Maturity**: Battle-tested.
- **Home**: https://www.asyncapi.com

### tRPC
- **Strong at**: End-to-end type-safe RPC for TypeScript-only stacks.
- **Superpower**: Zero codegen — types flow from server to client via TS inference alone.
- **Tauri-fit**: Worth studying as the *DX north star* for your Rust↔TS IPC. Crates like `tauri-specta` aim at the same feel.
- **Maturity**: Battle-tested.
- **Home**: https://trpc.io

### ConnectRPC
- **Strong at**: gRPC-compatible RPC that also works in browsers.
- **Superpower**: One protobuf service, three protocols (gRPC, gRPC-Web, Connect) without a proxy.
- **Tauri-fit**: Strong sidecar option when you want the same stubs to work in the webview *and* a CLI/sidecar.
- **Maturity**: Battle-tested (Buf).
- **Home**: https://connectrpc.com

---

## 5. Streaming / Event DSLs

### Riemann
- **Strong at**: Stream processing for monitoring events with a Clojure DSL.
- **Superpower**: Compose `where`/`by`/`rollup` predicates to define alerts as code.
- **Tauri-fit**: Inspirational only — the streaming-predicate DSL maps nicely onto a "subscribe to a slice of state" IPC primitive.
- **Maturity**: Mature (declining usage).
- **Home**: https://riemann.io

### Apache Beam SDKs
- **Strong at**: Unified batch + streaming pipeline DSL portable across runners.
- **Superpower**: Same pipeline runs on Flink, Dataflow, Spark; explicit windowing/watermarks/triggers.
- **Tauri-fit**: Overkill in-process. Use only if your sync backend is a real data pipeline.
- **Maturity**: Battle-tested.
- **Home**: https://beam.apache.org

### Materialize SQL
- **Strong at**: Streaming SQL with strong consistency on incremental views.
- **Superpower**: Standard SQL `CREATE MATERIALIZED VIEW` over Kafka/Postgres CDC, kept eventually-consistent in milliseconds via differential dataflow.
- **Tauri-fit**: Inspirational — differential dataflow is a key technique for incremental UI rendering from a reactive store.
- **Maturity**: Battle-tested.
- **Home**: https://materialize.com

### Flink SQL
- **Strong at**: Streaming SQL with rich windowing.
- **Superpower**: Exactly-once state semantics + SQL surface for unbounded streams.
- **Tauri-fit**: Backend-only.
- **Maturity**: Battle-tested.
- **Home**: https://flink.apache.org

### Differential Dataflow / Timely Dataflow (Rust)
- **Strong at**: Incremental computation on changing collections.
- **Superpower**: Rust library underpinning Materialize — milliseconds-latency incremental joins/aggregations with proven correctness.
- **Tauri-fit**: Strong candidate to *power the reactive store* on the Rust side — frontend subscribes to a query, only diffs are pushed.
- **Maturity**: Battle-tested (research-grade quality).
- **Home**: https://github.com/TimelyDataflow/differential-dataflow

### NATS / NATS JetStream
- **Strong at**: Lightweight pub/sub messaging with subject-based routing.
- **Superpower**: Microsecond-latency pub/sub; subjects (`orders.>.status`) are the routing DSL; JetStream adds persistence.
- **Tauri-fit**: Could be the in-process *and* network message bus — `async-nats` is a great Rust client; subjects scale from local IPC to multi-device sync.
- **Maturity**: Battle-tested.
- **Home**: https://nats.io

---

## 6. Routing / Middleware DSLs

### Envoy / xDS
- **Strong at**: Declarative L7 traffic config (gRPC API + YAML).
- **Superpower**: Hot-reloadable routing/retry/circuit-breaking config across a fleet.
- **Tauri-fit**: Inspirational for a hot-reloadable IPC route table for plugins.
- **Maturity**: Battle-tested.
- **Home**: https://www.envoyproxy.io

### Caddy (Caddyfile)
- **Strong at**: Human-friendly reverse proxy DSL with auto-HTTPS.
- **Superpower**: Five-line configs replace 200-line nginx.
- **Tauri-fit**: Sidecar reverse proxy if your app exposes local HTTP services.
- **Maturity**: Battle-tested.
- **Home**: https://caddyserver.com

### Tower (Rust)
- **Strong at**: Composable middleware as `Service<Req> → Future<Res>`.
- **Superpower**: One trait; layer rate-limiting, retries, tracing, auth onto any RPC type.
- **Tauri-fit**: *The* answer for IPC middleware on the Rust side — wrap each command handler with auth/logging/rate-limit layers.
- **Maturity**: Battle-tested.
- **Home**: https://github.com/tower-rs/tower

---

## 7. Sync / CRDT / Local-First

### Automerge
- **Strong at**: JSON-shape CRDT with full op history.
- **Superpower**: Time-travel through document history; rich-text CRDT (Automerge 2 / 3) with cursor stability.
- **Tauri-fit**: Top-tier candidate for a local-first sync engine — `automerge-rs` runs in the Rust core, `@automerge/automerge` (WASM) runs in the webview, share docs between them and the network.
- **Maturity**: Battle-tested (Ink & Switch, several startups).
- **Home**: https://automerge.org

### Yjs
- **Strong at**: Performance-tuned CRDT for collaborative editing.
- **Superpower**: Smallest wire format and fastest editor performance among CRDTs; ProseMirror/Tiptap/Monaco bindings exist.
- **Tauri-fit**: If your app has any text editor surface, Yjs in the webview + a Rust port (`yrs`) on the backend is the obvious pick.
- **Maturity**: Battle-tested.
- **Home**: https://yjs.dev

### Loro
- **Strong at**: New-generation CRDT in Rust with versioned history.
- **Superpower**: Rich-text + tree CRDTs with fast bulk loading; explicit version DAG with Git-like checkout.
- **Tauri-fit**: Excellent because it's already Rust-first; ships WASM bindings for the webview.
- **Maturity**: Emerging (1.0 in 2024).
- **Home**: https://loro.dev

### Replicache / Reflect / Zero (Rocicorp)
- **Strong at**: Sync engine with mutator-based optimistic UI.
- **Superpower**: Server-authoritative *but* feels instant — mutators run client-side and re-run on the server canonically. Zero adds query subscriptions.
- **Tauri-fit**: Great architectural reference for the offline-first mutator pattern; library is JS-side, you'd implement the server in Rust.
- **Maturity**: Battle-tested (Replicache); Zero is emerging.
- **Home**: https://replicache.dev / https://zero.rocicorp.dev

### Electric SQL
- **Strong at**: Postgres ↔ SQLite active-active sync.
- **Superpower**: Use plain SQL on the client; framework handles conflict resolution via shape subscriptions.
- **Tauri-fit**: If your Tauri app uses SQLite locally and Postgres in the cloud, this is a near-drop-in sync engine.
- **Maturity**: Emerging.
- **Home**: https://electric-sql.com

### Iroh
- **Strong at**: Rust-first peer-to-peer sync over QUIC with content-addressed blobs.
- **Superpower**: Built-in NAT traversal, hole punching, and blob distribution; Willow-style document sync.
- **Tauri-fit**: First-class fit for P2P-flavored Tauri apps — drop the crate in, get device-to-device sync without a server.
- **Maturity**: Emerging (rapid progress, several production users).
- **Home**: https://iroh.computer

### libp2p
- **Strong at**: Modular P2P networking stack (transports, NAT, DHT, pubsub).
- **Superpower**: Mix-and-match transports (TCP, QUIC, WebRTC, WebTransport) with the same identity layer; gossipsub is the proven pubsub for P2P.
- **Tauri-fit**: rust-libp2p is the substrate for any serious P2P feature; pair with Iroh or use directly.
- **Maturity**: Battle-tested (IPFS, Ethereum, Polkadot).
- **Home**: https://libp2p.io

### Hypercore / Holepunch
- **Strong at**: Append-only signed logs for P2P data.
- **Superpower**: Sparse replication — peers fetch only the byte ranges they need; Hyperbee/Hyperdrive layer DBs on top.
- **Tauri-fit**: JS-heavy ecosystem; useful if frontend already uses it. Iroh is more Rust-native.
- **Maturity**: Battle-tested (Beaker, Keet).
- **Home**: https://docs.holepunch.to

### Braid-HTTP
- **Strong at**: Synchronization extensions to HTTP (versions, subscriptions, patches).
- **Superpower**: Treats HTTP as a sync protocol — `Subscribe: keep-alive`, `Patches: ...` headers turn any resource into a synced state.
- **Tauri-fit**: Worth following as a standard if you want sync over plain HTTP.
- **Maturity**: Experimental.
- **Home**: https://braid.org

### Jepsen (testing framework, not a protocol)
- **Strong at**: Verifying distributed system claims under partition/clock skew.
- **Superpower**: Has caught correctness bugs in nearly every major DB; the public Jepsen reports are the gold standard.
- **Tauri-fit**: If you publish a sync engine, Jepsen-test it before claiming consistency guarantees.
- **Maturity**: Battle-tested.
- **Home**: https://jepsen.io

### SSB (Secure Scuttlebutt)
- **Strong at**: Append-only signed feeds with gossip replication.
- **Superpower**: Fully offline-capable social protocol — peers exchange feeds via any transport (USB stick included).
- **Tauri-fit**: Reference design for sneakernet-tolerant sync.
- **Maturity**: Mature in niche communities.
- **Home**: https://scuttlebutt.nz

---

## 8. Exotic / Honorable Mentions

### QUIC / HTTP/3 (quinn, s2n-quic)
- **Strong at**: UDP-based stream multiplexing without head-of-line blocking.
- **Superpower**: Connection migration (laptop suspend → wake on different network keeps the connection); 0-RTT resumption.
- **Tauri-fit**: Use `quinn` for any custom network protocol; pairs naturally with Iroh.
- **Maturity**: Battle-tested.
- **Home**: https://github.com/quinn-rs/quinn

### WebTransport
- **Strong at**: QUIC streams + datagrams in browsers.
- **Superpower**: Bidirectional streams from a webview without WebSocket's framing limitations.
- **Tauri-fit**: Once webview support stabilizes, ideal for low-latency frontend↔server when bypassing the local Rust core.
- **Maturity**: Emerging.
- **Home**: https://www.w3.org/TR/webtransport/

### WAMP (Web Application Messaging Protocol)
- **Strong at**: Unified RPC + Pub/Sub over websockets.
- **Superpower**: Both patterns share one connection, one auth, one router (Crossbar.io).
- **Tauri-fit**: Inspirational design for the IPC layer — RPC + pub/sub on a single channel is exactly what desktop apps need.
- **Maturity**: Mature (niche).
- **Home**: https://wamp-proto.org

### Cap'n Proto RPC (separately worth calling out)
- **Strong at**: Object-capability RPC with promise pipelining.
- **Superpower**: Send method calls on results before they arrive — collapses chained IPC round-trips.
- **Tauri-fit**: Best-in-class model for plugin↔core IPC where capability passing matters.
- **Maturity**: Battle-tested.
- **Home**: https://capnproto.org/rpc.html

### Erlang Distribution Protocol
- **Strong at**: Transparent inter-node messaging.
- **Superpower**: `Pid ! Msg` works identically locally and across the network.
- **Tauri-fit**: Aspirational target for IPC ergonomics — the developer shouldn't care if the recipient is the webview, a plugin, or a remote peer.
- **Maturity**: Battle-tested.
- **Home**: https://www.erlang.org/doc/apps/erts/erl_dist_protocol.html

### FIDL (Fuchsia IDL)
- **Strong at**: Capability-secure IPC for Google's Fuchsia OS.
- **Superpower**: Channels carry typed messages + handle (capability) transfer; the entire OS API surface is FIDL.
- **Tauri-fit**: Inspirational for a capability-aware plugin IPC.
- **Maturity**: Battle-tested in Fuchsia.
- **Home**: https://fuchsia.dev/fuchsia-src/concepts/fidl

### WIT / Component Model (WebAssembly)
- **Strong at**: Language-agnostic interfaces for WASM components.
- **Superpower**: Define a `world` in WIT, compile any component (Rust, Go, JS) and they interop with shared-nothing typed values.
- **Tauri-fit**: *The* answer for a sandboxed plugin system — host plugins as WASM components, define IPC via WIT, get language-portable plugins.
- **Maturity**: Emerging (Preview 2 / 3).
- **Home**: https://component-model.bytecodealliance.org

### Cap'n Web
- **Strong at**: Cap'n Proto-like RPC for browsers (Cloudflare).
- **Superpower**: Promise pipelining + capability passing in JS over WebSocket.
- **Tauri-fit**: Direct fit — could be the literal frontend half of the IPC bridge.
- **Maturity**: Emerging (2024).
- **Home**: https://github.com/cloudflare/capnweb

---

## Cross-cutting Takeaways

- **Two IPC tiers**: Tauri-likes need a *cheap, type-safe in-process* bridge (Rust↔webview) and a *capability-aware, possibly remote* bridge (plugins, peers, sync). Don't force one tech to do both — MessagePack/Bebop for the hot path, Cap'n Proto / WIT for the structured one.
- **Capabilities beat ACLs**: Cap'n Proto, FIDL, WIT, and Pony all converge on capability-passing as the right plugin/sandbox abstraction. ACL-style permission checks age poorly.
- **Promise pipelining is the most under-used IPC trick.** Cap'n Proto proved it eliminates round-trips; copy the idea even if you don't adopt the library.
- **Differential dataflow is the secret weapon** for reactive frontends. Materialize and Timely Dataflow show you can incrementalize SQL-like queries — same trick maps onto "subscribe to this slice of app state."
- **CRDT choice depends on data shape**: rich text → Yjs/Loro/Automerge; JSON docs → Automerge/Loro; relational → Electric SQL/Zero. Don't pick one CRDT for everything.
- **QUIC + libp2p + Iroh is a stackable P2P story** that's now Rust-native enough to embed without writing networking from scratch.
- **GraphQL/AsyncAPI/Smithy give you docs for free** — even for IPC-only contracts, the tooling pays for itself in onboarding and debugging.
- **WIT/Component Model is the long-term plugin bet.** Rolling your own ABI is fine today; in 2-3 years, WASM components will be the default extensibility surface.
- **NATS subjects scale from in-process to internet** with the same routing model — worth considering as the unifying message bus.
- **Test sync claims with Jepsen-style chaos testing**, or don't make the claims. Users notice.

---

## Quick Index by Tauri-Concern

| Tauri concern | Top picks | Honorable mentions |
|---|---|---|
| Rust↔webview IPC (hot path) | MessagePack, Bebop, GraphQL SDL | tRPC-style codegen, JSON Schema |
| Plugin protocol (sandboxed) | WIT/Component Model, Cap'n Proto | FIDL (concept), Pony caps (concept) |
| Plugin protocol (sidecar) | gRPC/tonic, ConnectRPC, Twirp | Cap'n Proto RPC |
| Reactive store / subscriptions | Differential Dataflow, GraphQL subscriptions | Materialize SQL (concept), Riemann (concept) |
| Local-first sync engine | Automerge, Loro, Yjs, Iroh | Electric SQL, Replicache/Zero |
| P2P networking | Iroh, libp2p, quinn (QUIC) | Hypercore, SSB |
| Message bus (in-proc + net) | NATS / async-nats, Tower | WAMP (concept) |
| Schema / API contract | Smithy, GraphQL SDL, JSON Schema | OpenAPI, AsyncAPI |
| Binary file formats / parsing | Kaitai Struct, Hammer/Nail | Wireshark dissectors |
| Cryptographic / signed payloads | Borsh, CBOR (COSE), ASN.1 | Ion |
| Middleware composition | Tower (Rust) | Envoy/xDS (concept) |
| Multi-language sidecars | gRPC, Cap'n Proto, Protobuf | Thrift |
| Fault-tolerant backend services | Erlang/Elixir, Gleam | Pony (concept) |
| Streaming/event surface | NATS JetStream, AsyncAPI | Beam, Flink/Materialize SQL |
| Correctness verification | Jepsen | Nail (round-trip safety) |

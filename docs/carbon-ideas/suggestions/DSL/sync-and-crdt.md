# Sync, CRDTs, and Local-First

> A Tauri-like framework is naturally a local-first app shell, and once users have data they'll want it on multiple devices. The question is which CRDT for which data shape, which transport for the bytes, and which incremental engine for the reactive UI. None of these are "general-purpose languages" — they are libraries with their own data DSLs and protocol grammars, which is why they belong here.

## Automerge
**What it is:** JSON-shape CRDT with full op history.
**Superpower:** Time-travel through document history; rich-text CRDT (Automerge 2/3) with cursor stability.
**Where it plugs in:** General-purpose local-first sync engine — `automerge-rs` in the Rust core, `@automerge/automerge` (WASM) in the webview, share docs across both and the network.
**Maturity:** Battle-tested (Ink & Switch, several startups).
**Home:** https://automerge.org

## Yjs
**What it is:** Performance-tuned CRDT for collaborative editing.
**Superpower:** Smallest wire format and fastest editor performance among CRDTs; ProseMirror/Tiptap/Monaco bindings ship with it.
**Where it plugs in:** Any text-editor surface — webview-side Yjs + Rust-side `yrs` is the obvious pairing.
**Maturity:** Battle-tested.
**Home:** https://yjs.dev

## Loro
**What it is:** New-generation CRDT in Rust with versioned history.
**Superpower:** Rich-text + tree CRDTs with fast bulk loading; explicit version DAG with Git-like checkout.
**Where it plugs in:** Rust-first projects that want CRDT history without rolling Automerge — ships WASM bindings for the webview.
**Maturity:** Emerging (1.0 in 2024).
**Home:** https://loro.dev

## Replicache / Reflect / Zero (Rocicorp)
**What it is:** Sync engine with mutator-based optimistic UI.
**Superpower:** Server-authoritative *but* feels instant — mutators run client-side and re-run on server canonically. Zero adds typed query subscriptions.
**Where it plugs in:** Architectural reference for offline-first mutator pattern; library is JS, server is yours to write.
**Maturity:** Battle-tested (Replicache); Zero is emerging.
**Home:** https://replicache.dev / https://zero.rocicorp.dev

## Electric SQL
**What it is:** Postgres ↔ SQLite active-active sync.
**Superpower:** Plain SQL on the client; framework handles conflict resolution via shape subscriptions.
**Where it plugs in:** SQLite local + Postgres cloud is a near-drop-in sync engine — best fit when your data shape is relational, not document.
**Maturity:** Emerging.
**Home:** https://electric-sql.com

## Iroh
**What it is:** Rust-first peer-to-peer sync over QUIC with content-addressed blobs.
**Superpower:** Built-in NAT traversal, hole punching, blob distribution; Willow-style document sync.
**Where it plugs in:** First-class fit for P2P-flavored apps — drop the crate in, get device-to-device sync without a server.
**Maturity:** Emerging (rapid progress, several production users).
**Home:** https://iroh.computer

## libp2p
**What it is:** Modular P2P networking stack (transports, NAT, DHT, pubsub).
**Superpower:** Mix-and-match transports (TCP, QUIC, WebRTC, WebTransport) with one identity layer; gossipsub is the proven P2P pubsub.
**Where it plugs in:** `rust-libp2p` as the substrate for any serious P2P feature; pair with Iroh or use directly.
**Maturity:** Battle-tested (IPFS, Ethereum, Polkadot).
**Home:** https://libp2p.io

## Hypercore / Holepunch
**What it is:** Append-only signed logs for P2P data with sparse replication.
**Superpower:** Peers fetch only the byte ranges they need; Hyperbee/Hyperdrive layer DBs on top.
**Where it plugs in:** JS-heavy ecosystem; useful if the frontend already uses it. Iroh is more Rust-native.
**Maturity:** Battle-tested (Beaker, Keet).
**Home:** https://docs.holepunch.to

## Braid-HTTP
**What it is:** Synchronization extensions to HTTP (versions, subscriptions, patches).
**Superpower:** Treats HTTP as a sync protocol — `Subscribe: keep-alive`, `Patches: ...` headers turn any resource into a synced state.
**Where it plugs in:** Worth tracking as a standard for sync over plain HTTP.
**Maturity:** Experimental.
**Home:** https://braid.org

## Differential Dataflow / Timely Dataflow
**What it is:** Rust libraries for incremental computation on changing collections.
**Superpower:** Milliseconds-latency incremental joins/aggregations with proven correctness — underpins Materialize.
**Where it plugs in:** *The* engine to power a reactive store on the Rust side — frontend subscribes to a query, only diffs are pushed.
**Maturity:** Battle-tested (research-grade quality).
**Home:** https://github.com/TimelyDataflow/differential-dataflow

## NATS / NATS JetStream
**What it is:** Lightweight pub/sub with subject-based routing; JetStream adds persistence.
**Superpower:** Microsecond-latency pub/sub; subjects (`orders.>.status`) are the routing DSL; same model scales from in-process to internet.
**Where it plugs in:** Unifying message bus — `async-nats` is great Rust client; subjects span IPC, plugins, and multi-device.
**Maturity:** Battle-tested.
**Home:** https://nats.io

## SSB (Secure Scuttlebutt)
**What it is:** Append-only signed feeds with gossip replication.
**Superpower:** Fully offline-capable — peers exchange feeds via any transport (USB stick included).
**Where it plugs in:** Reference design for sneakernet-tolerant sync.
**Maturity:** Mature in niche communities.
**Home:** https://scuttlebutt.nz

## Materialize SQL (concept)
**What it is:** Streaming SQL with strong consistency on incremental views.
**Superpower:** Standard SQL `CREATE MATERIALIZED VIEW` over CDC, kept consistent in milliseconds via differential dataflow.
**Where it plugs in:** Conceptual — differential dataflow is the technique to lift into the framework's reactive store.
**Maturity:** Battle-tested.
**Home:** https://materialize.com

## Recommendation for this framework

**CRDT choice depends on data shape.** There is no universal winner. For collaborative *text*, **Yjs** (webview) + `yrs` (Rust) is the unambiguous pick — smallest wire format, fastest editor, plugs straight into ProseMirror/Monaco. For document/JSON shapes, **Automerge** is the pragmatic default with the deepest production track record; **Loro** is the Rust-first upstart and a good pick for greenfield projects that want first-class history. For *relational* data, **Electric SQL** is essentially drop-in if you already use SQLite locally and Postgres in cloud. Don't pick one CRDT for all three; the impedance mismatch costs more than the polyglot library cost.

**For the transport, Iroh is the Rust-native bet.** It pairs QUIC, NAT traversal, hole punching, and content-addressed blobs into one crate that actually works on consumer networks. Use `rust-libp2p` directly only if you need its specific gossipsub or DHT semantics; for "make these two devices sync without a server," Iroh is faster to ship.

**Differential Dataflow is the secret weapon for the reactive store.** This is the underappreciated insight: the frontend subscribing to "give me everything matching this query and push diffs" maps directly onto Timely/Differential Dataflow's incremental compute model. Materialize proved it works with full SQL; you don't need full SQL — you need the diff-pushing primitive. Build the reactive store on top of `differential-dataflow` and the rest of the framework gets reactive subscriptions for free.

**NATS subjects scale from in-process to multi-device with one routing model.** Worth strong consideration as the framework's unifying message bus, with `async-nats` providing a great Rust client. The subject grammar (`app.window.123.event`) is itself a tiny DSL that doubles as a permission scoping mechanism.

Treat **Replicache/Zero**, **Hypercore**, **SSB**, and **Braid-HTTP** as architectural references rather than dependencies. Their ideas — mutator-based optimistic UI, sparse replication, signed feeds, HTTP-as-sync — are worth borrowing without the libraries themselves. **Test sync claims with Jepsen-style chaos before publishing them**; users notice when "consistent" is a marketing word.

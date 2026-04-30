# Schemas and IPC IDLs

> A Tauri-like framework lives or dies by its IPC contract. The wire format dictates how fast Rust↔webview chat is, the schema language dictates how typed it feels in editors, and the codegen story dictates whether plugin authors curse you. There are two distinct tiers — the *hot path* (Rust↔webview, every frame) and the *structured boundary* (plugins, sidecars, sync peers) — and they should not be served by the same DSL.

## Protocol Buffers (Protobuf)
**What it is:** Tag-numbered binary schema with codegen for ~25 languages.
**Superpower:** Forward/backward compatibility via field tags; ubiquitous tooling; pairs natively with gRPC.
**Where it plugs in:** Sidecar↔core IPC, multi-language plugin protocol. Overkill for Rust↔JS in-process.
**Maturity:** Battle-tested.
**Home:** https://protobuf.dev

## Cap'n Proto
**What it is:** Zero-copy schema + capability-based RPC with promise pipelining.
**Superpower:** The wire format *is* the in-memory format — no parse step. Promise pipelining collapses chained round-trips.
**Where it plugs in:** Plugin↔core IPC where capability passing matters. `capnp-rust` is solid; Cloudflare Workers ship on it.
**Maturity:** Battle-tested.
**Home:** https://capnproto.org

## FlatBuffers
**What it is:** Zero-copy reads with random access into binary blobs.
**Superpower:** Designed for game engines and mobile — read fields without unpacking, no allocation.
**Where it plugs in:** Large data blobs shared with the webview via SharedArrayBuffer (search index, embeddings).
**Maturity:** Battle-tested.
**Home:** https://flatbuffers.dev

## MessagePack
**What it is:** JSON-shaped data in a compact binary form, schemaless by default.
**Superpower:** Drop-in for JSON with ~30-50% size reduction; no codegen step; `rmp-serde` + `@msgpack/msgpack` is two-line integration.
**Where it plugs in:** The Rust↔webview hot path. Faster than JSON, simpler than Protobuf.
**Maturity:** Battle-tested.
**Home:** https://msgpack.org

## Bebop
**What it is:** Schema-based binary serialization optimized for browser↔server payloads.
**Superpower:** Beats Protobuf and MessagePack on encode/decode benchmarks; first-class TS codegen.
**Where it plugs in:** Hot path with codegen — when MessagePack's schemaless model leaves too much typing on the floor.
**Maturity:** Emerging (production at Rainway).
**Home:** https://github.com/betwixt-labs/bebop

## CBOR
**What it is:** IETF-standardized compact binary JSON (RFC 8949).
**Superpower:** Powers COSE (signing), CWT (tokens), WebAuthn payloads — the standardized choice when you'll cross crypto boundaries.
**Where it plugs in:** Anywhere you need a signed/encrypted payload format that interops with web standards. `ciborium` in Rust.
**Maturity:** Battle-tested.
**Home:** https://cbor.io

## Borsh
**What it is:** Deterministic, canonical binary serialization (NEAR/Solana origin).
**Superpower:** Same input → identical bytes, every time. Mandatory if you sign or hash payloads.
**Where it plugs in:** Signed CRDT ops, content-addressed plugin manifests, anything that goes through a hash.
**Maturity:** Battle-tested in crypto.
**Home:** https://borsh.io

## JSON Schema
**What it is:** Validation DSL for JSON documents.
**Superpower:** Universal — every language has a validator; can drive form generation, API validation, and docs from one source.
**Where it plugs in:** When you want plain-JSON wire format with a portable validator. Less expressive than CUE/Pkl but every IDE understands it.
**Maturity:** Battle-tested.
**Home:** https://json-schema.org

## Smithy
**What it is:** AWS-grown protocol-agnostic IDL with a rich trait system.
**Superpower:** One model → REST + gRPC + Cap'n Proto + SDK codegen; constraint traits (`@length`, `@pattern`, `@range`) catch bugs at the schema layer.
**Where it plugs in:** When you ship both an HTTP API and an IPC API and need them to stay in lockstep.
**Maturity:** Battle-tested at AWS.
**Home:** https://smithy.io

## TypeSpec
**What it is:** Microsoft's API description DSL with TypeScript-flavored syntax.
**Superpower:** Concise authoring DX; multi-target codegen (OpenAPI, JSON Schema, Protobuf).
**Where it plugs in:** Same niche as Smithy with arguably nicer authoring; pick whichever your team will actually maintain.
**Maturity:** Growing fast.
**Home:** https://typespec.io

## GraphQL SDL
**What it is:** Typed query DSL with client-driven field selection.
**Superpower:** Frontend asks for exactly the shape it needs; subscriptions push updates over WebSocket.
**Where it plugs in:** Rust↔webview IPC contract when you want a "view layer" abstraction; `async-graphql` in Rust is excellent.
**Maturity:** Battle-tested.
**Home:** https://graphql.org

## Pkl
**What it is:** Typed config language (Apple) with class/module model and codegen to Swift/Kotlin/Java/Go/etc.
**Superpower:** Single source of truth → typed bindings in many languages; defaulted fields, computed properties, amends/inheritance.
**Where it plugs in:** Plugin manifests and framework config; pairs perfectly with the IPC schema layer if you want one DSL spanning both.
**Maturity:** Apple-backed, rapidly adopted.
**Home:** https://pkl-lang.org

## Apache Avro
**What it is:** Schema-driven serialization for streaming/big data.
**Superpower:** Schema travels with the data via Schema Registry; superb for Kafka pipelines.
**Where it plugs in:** Niche — only if your sync engine writes to event-stream backends. Otherwise Protobuf wins.
**Maturity:** Battle-tested.
**Home:** https://avro.apache.org

## ASN.1
**What it is:** Rigorous binary schema language for telecom/crypto.
**Superpower:** 40+ years of tooling; powers X.509, LDAP, SNMP, 5G NR.
**Where it plugs in:** Cert parsing, telecom interop. Use `rasn` (Rust). Otherwise skip.
**Maturity:** Battle-tested.
**Home:** https://www.itu.int/en/ITU-T/asn1

## Recommendation for this framework

**Two tiers, two winners.** For the Rust↔webview hot path, ship **MessagePack** by default and offer **Bebop** for users who want codegen-typed payloads. JSON stays as the dev/debug fallback. Resist the urge to use Protobuf here — its codegen ceremony ruins the in-process call site, and there is nothing to interop with on the other side of the bridge.

For the structured boundary (plugins, sidecars, sync peers, signed payloads) the answer depends on who runs the code. **WIT + Component Model** wins the moment a plugin is sandboxed (see `sandboxing-and-runtime.md`). For a non-WASM sidecar, **Cap'n Proto** with promise pipelining is the under-used trick of the decade and the Rust crate is solid; **Protobuf + tonic** is the boring, ubiquitous fallback. **Borsh** is non-negotiable for any payload that gets hashed or signed.

For the *schema* itself — the document that drives codegen and validation — **Pkl** is the strongest pick because it generates typed Rust *and* TS bindings from one source, which is exactly the framework's two-language reality. **Smithy** or **TypeSpec** are rational alternatives; **JSON Schema** is the ecumenical fallback when you need every IDE in the world to understand your contract. **GraphQL SDL** is a great IPC contract specifically when the renderer thinks in views, but it is not a replacement for a manifest format.

Avoid the temptation to pick one DSL for everything. The hot-path serializer, the structured-boundary IDL, and the schema-authoring language are three different problems. Conflating them costs you either performance (using Cap'n Proto for every hover event) or types (using MessagePack for plugin manifests).

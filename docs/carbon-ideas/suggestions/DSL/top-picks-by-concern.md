# Top DSL Picks by Framework Concern

> One matrix, opinionated. For each concern in a Tauri-like framework, this file names the winner, the runner-up, and the rationale in one paragraph. Use this as the starting point; drill into the topic file when the call gets close.

## The matrix

| Concern | Winner | Runner-up | Why |
|---|---|---|---|
| Plugin sandbox runtime | **Wasmtime + WIT + WASI** | Extism | Capability-typed, polyglot, fuzz-hardened. Component Model is the long-term ABI. |
| Plugin manifest format | **Pkl** | CUE | Codegens typed Rust *and* TS bindings from one schema. |
| IPC permission policy | **Cedar** | Rego | Designed for analyzability; Dafny-verified evaluator; Rust-native. |
| Per-call delegation tokens | **Biscuit** | Macaroons | Datalog rules + offline attenuation; cryptographically verifiable. |
| Hot-path Rust↔webview wire | **MessagePack** | Bebop | JSON-shaped, zero codegen, ~30-50% smaller than JSON. |
| Structured plugin/sidecar IPC | **Cap'n Proto** | Protobuf | Promise pipelining + capability-aware RPC. |
| IPC schema authoring | **Pkl** | Smithy / TypeSpec | One source → Rust + TS. Same DSL as manifest. |
| Hashed/signed payload format | **Borsh** | CBOR (COSE) | Canonical bytes for content addressing. |
| Mutual-auth IPC channel | **Noise (`Noise_XX`)** | TLS 1.3 | Pattern DSL chooses your security properties; `snow` is clean Rust. |
| Verified crypto primitives | **HACL\*** (`hacl-star` crate) | Jasmin | Memory-safe, constant-time, used by Firefox/WireGuard. |
| Plugin signing | **Sigstore** | Long-lived author keys | OIDC-backed; transparency log; no PKI to run. |
| Update channel | **TUF** | Plain signed bundles | Multi-role keys survive single-key compromise. |
| Build provenance | **SLSA + in-toto** | None | Mandatory if there's a plugin store. |
| SBOM format | **CycloneDX** | SPDX | Slightly stronger tooling momentum; EU CRA references it. |
| Vuln scanning | **OSV-Scanner** | Trivy | Unified schema across language ecosystems. |
| Reactive store | **Differential Dataflow** | Hand-rolled signals | Incremental compute with milliseconds-class diff push. |
| Local-first sync (text) | **Yjs (+ `yrs`)** | Loro | Smallest wire format, fastest editor; ProseMirror/Monaco bindings. |
| Local-first sync (docs/JSON) | **Automerge** | Loro | Deepest production track record; rich-text in v2/v3. |
| Local-first sync (relational) | **Electric SQL** | Replicache | Postgres ↔ SQLite drop-in; SQL on the client. |
| P2P transport | **Iroh** | rust-libp2p | QUIC + NAT punch + content-addressed blobs out of the box. |
| Message bus | **NATS** (`async-nats`) | Tower | Subjects scale from in-process to multi-device with one model. |
| Protocol verification | **P-language** | Quint | Programs are executable AND model-checkable. |
| State-machine spec (UI) | **XState** | SCXML | Visual editor round-trips with code; v5 TS inference. |
| Permission-model proof | **Alloy** | TLA+ | Visual counterexample generator; perfect for capability schemas. |
| Custom IR optimization | **Egglog** | Hand-rolled passes | Equality saturation; production-tested in Cranelift. |
| Static analysis (rules) | **Semgrep** | CodeQL | Pattern rules look like code; massive registry. |
| Static analysis (taint) | **CodeQL** | Soufflé | Free for OSS, deep dataflow, GitHub-native. |
| Rust verification | **Kani** | Verus | Cargo-native bounded model checker; AWS-built. |
| One-off authz proof | **Dafny** | Coq/Lean 4 | AWS used it to prove Cedar; pragmatic SMT. |
| Format-spec parsers | **EverParse / F\*** | Hand-rolled `nom` | Verified memory-safe parsers; Cloudflare ships QUIC parsing on it. |
| User file format parsing | **Kaitai Struct** | Hand-rolled | Schema once; multi-language codegen; hex viewer included. |
| General Rust parsing | **Pest** | nom | PEG with ergonomic grammar; readable error messages. |
| Regex (single pattern) | **`regex` crate (RE2)** | PCRE2 | Linear time; safe for untrusted input. |
| Regex (multi pattern) | **Hyperscan** | RE2 set scanning | SIMD NFA; 10+ Gbps; multi-pattern was its design point. |
| GPU shaders | **WGSL** | Slang | Aligns with WebGPU; `naga` cross-compiles to all targets. |
| GPU compute (image) | **Halide** | Triton | Algorithm/schedule split; production at Adobe/Google. |
| CPU SIMD escape hatch | **ISPC** | `std::simd` | Powers Embree and UE5 Nanite; SPMD model is approachable. |
| Custom DSL substrate | **MLIR** | Hand-rolled tree-walker | Mojo, Triton, IREE, TVM all bet on it. |
| Theme / styling | **Tailwind** (+ Lightning CSS) | UnoCSS | Constraint discipline; v4 Oxide is Rust-native. |
| Typed CSS escape | **vanilla-extract** | Stitches (paused) | Zero runtime; full TS types for tokens/recipes. |
| UI macro DSL (Rust webview) | **Dioxus RSX** | Leptos `view!` | Closest reference design to a Tauri-like Rust framework. |
| Reactive primitive (Rust) | **Leptos signals** | Sycamore signals | Surgical DOM updates; Solid-flavored. |
| Native renderer alt. | **Slint** | Iced | Designer-friendly DSL; visual tooling round-trips. |
| Plugin scripting (in-proc) | **Rhai** | Lua via `mlua` | Pure Rust, native sandboxing knobs, no FFI. |
| Plugin scripting (Lispy) | **Steel** | Fennel | Used by Helix; Rust-embeddable Scheme. |
| Logging / tracing | **Rust `tracing`** | log + env_logger | `#[instrument]` is zero-ceremony; OTel export ready. |
| Observability conventions | **OpenTelemetry semconv** | Custom names | Cross-vendor portability; every backend understands the names. |
| Metrics query | **PromQL** | Custom DSL | Industry standard; pair with LogQL for logs. |
| Logs query | **LogQL** | Elasticsearch DSL | Same labels as PromQL; cheap label-indexed storage. |
| Build orchestration | **Cargo + Just** | Bazel/Buck2 | Bazel is overkill for typical app teams; ship a `justfile`. |
| Reproducible env | **Nix flakes** | Devcontainer | Bit-for-bit reproducible; `flake.nix` pins everything. |
| Toolchain pinning | **mise** | asdf | Polyglot, Rust-rewritten asdf, fast. |
| Release automation | **cargo-dist + release-plz** | goreleaser | Rust-native; multi-platform installers from `Cargo.toml`. |
| CI as code | **Dagger** | Earthly | Pipelines are typed programs; same locally and on any CI. |
| Property-based testing (Rust) | **proptest** | quickcheck | Persistence-based regression files. |
| PBT (TS) | **fast-check** | jsverify | Mature, integrates with Vitest/Jest. |
| BDD scenarios | **Gherkin** | none | Cross-platform smoke tests; UAT for plugin authors. |
| Sync correctness testing | **Jepsen + Elle** | none | If you publish consistency claims, you Jepsen them. |
| Docs (guides) | **MDX (Starlight)** | Docusaurus | Component-first; live examples inline. |
| Docs (PDF/spec) | **Typst** | LaTeX | 0.1s incremental render; real types; sane errors. |
| Docs (deep reference) | **Asciidoc + Antora** | MDX-only | `include::` and version matrix scale past flat MD. |

## Five sentences of opinion

1. **WIT + WASM Component Model is the architecture-defining choice.** Get this right and most other security/policy/sandbox decisions follow naturally; get it wrong and you ship a permission system that ages into a CVE pipeline.
2. **Pkl is the most-leveraged DSL in the stack** because it spans manifests, IPC schemas, and codegen, removing two duplicate definitions and one type-drift class of bugs.
3. **Cedar wins over Rego on the dimension that matters most for a framework: analyzability.** "Does any input cause Allow?" is the only question a plugin reviewer needs to answer at scale.
4. **Differential Dataflow is the secret weapon for the reactive layer** — a state-of-the-art incremental compute engine that few frameworks adopt because it sits at the wrong layer of the architecture diagram.
5. **OpenTelemetry semantic conventions cost zero and pay forever.** Every other observability decision (Prom, Loki, vendor-X) reduces to "configure the collector" once you commit to the standard names.

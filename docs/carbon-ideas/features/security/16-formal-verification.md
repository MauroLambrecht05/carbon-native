# 16 - Formal Verification Opportunities

## What it is

Formal verification means proving with mathematical rigor that a
program meets a specification. It is expensive and slow. It is
also the only technique that gives you a guarantee instead of an
empirical "we tested it." For most code in Carbon, formal
verification is not worth the cost. For a small set of components -
the capability/permission core, the IPC parser, the crypto
primitives, the update verifier - the cost is justified.

## Threat model

The classes of bug that formal verification eliminates: logic bugs
in the capability check (denied path returns Allow due to a copy-
paste), parser differentials (the strict decoder agrees with the
permissive one on inputs both accept but disagrees on inputs only
one accepts), arithmetic overflow in security-critical math,
constant-time violations in crypto.

These are the bugs least likely to be found by fuzzing and most
likely to be exploited.

## Why it matters here

Carbon is a security-first framework. The "security-first" claim
is verifiable in marketing terms only unless something rigorous
underwrites it. Pick a small set of components and prove them.

## Where to apply

### The capability core

The capability table - which calling realm can do what to which
handle - is a state machine. Specify it in TLA+ or Alloy;
machine-check the safety properties:

- "A realm cannot perform an op without a handle that authorises it."
- "A handle granted to realm A cannot be used by realm B."
- "Attenuation strictly narrows; the attenuated handle never
  authorises more than its parent."
- "Revocation removes all derived handles."

A TLA+ model is on the order of a few hundred lines and a few
person-weeks. The model directly informs the Rust API design and
lights up edge cases (attenuation across hot reload, revocation
during in-flight calls). Tools: TLA+ Toolbox, Apalache (faster
finite-state model checker).

For mechanised proof of the implementation matching the spec, the
candidates are:

- **Coq / Rocq** with property-based extraction (heavy).
- **F\*** with KaRaMeL extraction to C (the Project Everest model).
- **Verus** - SMT-backed verification of Rust functions, integrates
  with cargo. The most plausible path for a Rust codebase.
- **Kani** - bounded model checking for Rust via CBMC. Less rigorous
  than Verus but cheaper to deploy; catches a lot.

### The IPC parser

A parser differential between sender and receiver is a known
exploitation path (cf. JSON parser bugs in 2020-2024 in many
ecosystems). Mitigation: use a single canonical parser and prove it
is canonical, or generate the parser from a schema with a verified
generator.

Tools:

- **EverParse / 3D / Quackyducky** (Microsoft Research) - data-format
  verifier; generates verified C parsers from a format description.
  The parser provably refuses ambiguous inputs and produces canonical
  output. Used in production for QUIC parsing.
- **kaitai-struct** + **rust-protobuf** - generators with weaker
  formal claims but fewer hand-coded bugs.

Recommendation: write the Carbon-MsgPack canonical decoder once,
specify it formally (a small grammar), and either prove the Rust
implementation matches via Kani or generate the implementation from
EverParse.

### Crypto primitives

Do not roll your own. Use:

- **HACL\*** (the verified crypto library from INRIA / Microsoft
  Research, the engine behind Mozilla's NSS). Provably memory-safe,
  side-channel-free, functionally correct against an Algonquin spec.
  Available via `mozilla::pkix` and via Rust bindings.
- **fiat-crypto** - verified bignum arithmetic, used in BoringSSL
  and Firefox. The curve25519 and P-256 fast paths are
  fiat-generated.
- **aws-lc-rs** - AWS's fork of BoringSSL with FIPS validation; not
  end-to-end verified but FIPS 140-3 implies a level of formal
  rigor.
- **ring** - widely used Rust crypto, audited but not formally
  verified.

Pick `aws-lc-rs` for production today; track HACL\* for path-to-
verified crypto end-to-end.

### Bytecode verifier

If Carbon ever loads bytecode from an untrusted source, the
verifier is a security boundary. JVM and CLR's bytecode verifiers
are notoriously hard to get right and have had CVEs over decades.
Carbon's QuickJS bytecode is signed and never loaded from untrusted
sources today; if that ever changes, formalise the verifier.

### Update verifier

The TUF metadata verifier is small enough to verify. The Sigstore
verification primitives - signature, transparency log inclusion,
Merkle tree - are well-formalised in Coq and F\*. Use a vetted
library; do not write your own.

### Type-level capability proofs

Rust's type system can encode some capability properties:

- A `Cap<T>` that cannot be constructed except via the host's
  blessed factory.
- A `linear<T>` style affine type via take-only by-value functions.
- Phantom types that bind a handle to a realm: `Handle<R: Realm,
  T>`. The compiler refuses to use a handle in the wrong realm.

These are not formal proofs in the F\* sense; they are best-effort
type-system tricks. They eliminate large classes of bugs at
zero runtime cost.

### Property-based testing

Cheaper than formal proof, finds the same bugs in practice. Use
`proptest` and `quickcheck` for:

- The capability check: "for all (realm, op, table) the result
  matches the spec."
- The IPC decoder: "for all bytes, decode-then-encode is identity
  on accepted inputs."
- The handle table: "release-then-acquire is observably identity
  unless generation changed."

Run for 10,000+ cases per CI run; nightly for 1M+. Combine with
fuzzing for coverage-guided generation.

## Costs

- TLA+ spec of capability core: 2-4 person-weeks.
- Verus port of the capability check (a few hundred lines): 4-8
  person-weeks.
- EverParse-generated parser: 4 person-weeks integration.
- HACL\* integration: ~2 weeks plumbing; the upstream library is
  done.
- Property-based test suite: 1-2 person-weeks initial; ongoing.

## Failure modes

- The TLA+ model and the Rust implementation drift; the spec is
  green and the bug is in the code. Mitigation: extract or
  refinement-prove.
- The verified library has a non-verified bridge that introduces a
  bug. Mitigation: keep the bridge small and audit it as if it
  were unverified.
- The verification tool itself has bugs. Reasonable fear; use
  multiple tools and cross-check.

## Prior art

- *seL4* - verified microkernel. Information-flow non-interference
  proof. The aspirational reference.
- *CompCert* - verified C compiler. Production users include
  Airbus.
- *Project Everest* (Microsoft Research / INRIA / CMU) - HACL\*,
  EverParse, EverCrypt, Vale. Production use in Firefox NSS, Azure
  Linux, Windows kernel.
- *Cogent* - functional language for trustworthy systems.
- *Fiat-crypto* - generated bignum code in BoringSSL, Firefox.
- *Verus* - the Rust-friendly path; growing user base.
- *Kani* - Amazon-backed; deployed at AWS.
- *RustBelt* (MPI-SWS) - the foundational formalism for Rust
  semantics.

## Concrete recommendations

1. TLA+ model the capability core; machine-check the four invariants
   above; use it as the source of truth for the API design.
2. Generate the canonical IPC decoder from EverParse, or hand-write
   in Rust and verify with Kani.
3. Use `aws-lc-rs` in production; track HACL\* for migration when
   the Rust bindings mature.
4. Encode handle/realm pairings in the type system (`Handle<R, T>`
   phantom-typed).
5. Property-based test every security-critical state machine; run
   nightly for large iteration counts.

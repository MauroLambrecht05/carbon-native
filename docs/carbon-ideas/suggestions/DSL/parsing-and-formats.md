# Parsing and Binary Formats

> Tauri-shape frameworks die on parser bugs. Manifest parsers, IPC envelope decoders, URL handlers, custom file format readers — every one of them is a potential CVE if hand-rolled in unsafe code. The right move is to *describe* the format in a parser DSL and *generate* the parser, ideally with verified or round-trip-safe codegen.

## Kaitai Struct
**What it is:** Declarative binary format parsers via YAML schema; multi-language codegen.
**Superpower:** Write the schema once, generate parsers for C++/Java/Python/Rust/Go/JS, plus a hex-viewer GUI tool out of the box.
**Where it plugs in:** Reading user file formats (PSDs, ROMs, PCAPs, save files) and possibly the IPC binary frame.
**Maturity:** Battle-tested in reverse engineering.
**Home:** https://kaitai.io

## Hammer / Nail
**What it is:** Parser combinators for binary protocols with built-in safety.
**Superpower:** Nail generates the *encoder* from the same grammar — round-trip safety eliminates parser-differential bugs.
**Where it plugs in:** Variable-length/typed IPC frames you don't want to hand-parse in unsafe Rust.
**Maturity:** Experimental / academic.
**Home:** https://github.com/UpstandingHackers/hammer

## EverParse
**What it is:** Verified binary parser generator from F* (Microsoft Research).
**Superpower:** Generates C/WASM parsers with formal proofs of memory safety; Cloudflare uses it for QUIC parsing.
**Where it plugs in:** The manifest parser, the IPC envelope decoder — anywhere a parser bug is unacceptable.
**Maturity:** Production (Cloudflare, Microsoft); tooling is steep.
**Home:** https://project-everest.github.io/

## Pest
**What it is:** PEG parser generator for Rust with ergonomic grammar files.
**Superpower:** Pure-Rust, expressive grammar DSL, helpful error reporting.
**Where it plugs in:** Config and template parsing on the Rust side; small custom DSLs.
**Maturity:** Production.
**Home:** https://pest.rs

## Ragel
**What it is:** State-machine compiler for protocol parsing.
**Superpower:** Generates branch-table state machines competitive with hand-written C; Mongrel HTTP parser used it.
**Where it plugs in:** IPC framing, URL/path parsing, anywhere a tight FSM beats a recursive parser.
**Maturity:** Mature, low activity.
**Home:** https://www.colm.net/open-source/ragel/

## ANTLR
**What it is:** Adaptive LL(*) parser generator with multi-language targets.
**Superpower:** Mature tooling, large grammar library, IDE integration, error recovery.
**Where it plugs in:** Larger DSLs (your own scripting language, query language); overkill for IPC framing.
**Maturity:** Production.
**Home:** https://www.antlr.org

## RE2
**What it is:** Linear-time regex engine (no catastrophic backtracking).
**Superpower:** Guaranteed O(n) matching — safe for untrusted patterns.
**Where it plugs in:** Any user-provided regex (theme rules, search filters, extension matchers). Rust ecosystem `regex` crate is the same algorithm.
**Maturity:** Google production.
**Home:** https://github.com/google/re2

## Hyperscan
**What it is:** High-throughput multi-pattern regex (Intel).
**Superpower:** Matches thousands of regexes simultaneously at 10+ Gbps via SIMD NFA; powers Suricata IDS.
**Where it plugs in:** Overkill for UI but invaluable for log/text scanning, IDS-flavored features, content scanning at install time.
**Maturity:** Production.
**Home:** https://www.hyperscan.io

## P4
**What it is:** Programmable packet processing language for switches/NICs.
**Superpower:** One language describes parser, match-action tables, and deparser; compiles to ASIC, FPGA, or DPDK.
**Where it plugs in:** Inspirational only — its declarative parser/router pattern maps onto a "declarative IPC route table for plugins."
**Maturity:** Battle-tested in datacenter networking.
**Home:** https://p4.org

## Wireshark Lua dissectors
**What it is:** Declarative wire-format parsing for protocol analysis.
**Superpower:** Drop a `.lua` file in plugins dir and Wireshark renders your custom protocol in the GUI.
**Where it plugs in:** Ship a Wireshark dissector for your IPC frame format — instant DX win for debugging.
**Maturity:** Battle-tested.
**Home:** https://wiki.wireshark.org/Lua

## Scapy
**What it is:** Imperative Python DSL for crafting/sniffing packets.
**Superpower:** Compose protocols with `IP()/TCP()/Raw()` syntax — great for fuzz/edge testing.
**Where it plugs in:** Test harness for the IPC protocol — script malformed frames, confirm graceful handling.
**Maturity:** Battle-tested.
**Home:** https://scapy.net

## Lex / Flex (honorable mention)
**What it is:** Classical lexer generators.
**Superpower:** Generated lexers approach hand-written speed; decades of tooling.
**Where it plugs in:** Rarely the right pick in a modern Rust stack — Pest covers the same ground with friendlier ergonomics.
**Maturity:** Mature.
**Home:** https://github.com/westes/flex

## Recommendation for this framework

**EverParse is the right pick for parsers that absolutely cannot be wrong** — the manifest parser, the signed-token decoder, the IPC envelope. The tooling is heavy, but the formal memory-safety guarantee is unique and Cloudflare ships it in QUIC. Don't use it for everything; reserve it for the security-critical surface where a parser bug is a CVE.

**Pest is the workhorse for everything else.** Custom config syntax, small DSLs (theme rules, query languages, animation timelines), CLI argument grammars — the developer ergonomics are excellent and the Rust integration is native. Don't reach for ANTLR unless you're building a real programming language; the multi-language codegen rarely matters in a Rust-centric framework.

**Kaitai Struct is the answer for user file formats.** If your app needs to read PSDs, ROMs, save files, PCAPs, or any binary format, Kaitai's schema-once-parsers-everywhere model is a maintenance dream and the GUI hex-viewer is a debugging gift. The Rust target is solid.

**Use the standard `regex` crate (RE2 algorithm) by default; reach for Hyperscan only when you need multi-pattern at scale** — antivirus-style content scanning, log analysis features, anything where you'd otherwise compile thousands of regexes at runtime. Both are linear-time and safe for untrusted input; Hyperscan is just dramatically faster on the high end.

**Steal Nail's round-trip safety idea even if you don't use Nail.** A parser that has a verified-equivalent encoder is the cleanest defense against parser-differential bugs in a multi-implementation IPC. Roll this into your IPC framing if you write it by hand: every decode/encode pair has a property test that proves `encode(decode(x)) == x`.

**Ragel is a tight specialist** worth knowing about for hot-path framing if Pest's PEG runtime cost matters. Most projects never need it. **P4** is conceptual inspiration only — its declarative parser-table-deparser shape is a great mental model for an IPC routing layer, even though you'd never run a P4 compiler on a desktop. **Ship a Wireshark dissector for your IPC** as DX gravy; users debugging weird IPC issues will love you for it. **Scapy** belongs in your fuzz harness, not your build.

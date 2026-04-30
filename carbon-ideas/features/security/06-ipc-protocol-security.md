# 06 - IPC Protocol Security

## What it is

Carbon's IPC is a length-prefixed binary stream over a duplex pipe
(named pipe on Windows, socketpair on Unix), MessagePack payloads.
Three actors: the TS bundle (running in the JS engine), the host
(Rust), and plugins (in-process or, in the tier-2 model, in a child
process). The TS<->host wire is the externally exposed surface; the
host<->plugin wire is in-memory in tier 0/1 but on the wire in tier 2/3.

This document covers what the wire protocol must guarantee for that
surface to be a security boundary instead of a performance liability.

## Threat model

Three attackers:

1. **An attacker who can write to the pipe.** On Linux, this is
   anyone with access to the socket fd; on Windows, anyone who can
   open the named pipe object. With proper unix-socket file
   permissions (0700) and Windows DACLs, this is reduced to the
   user's own malware - which is real, given the threat model
   includes co-resident processes.
2. **A malicious plugin in tier-2 isolation** trying to escape via
   the IPC parser, or to forge messages from another plugin.
3. **A network attacker** when the protocol is used over a TCP
   loopback (devtools, host<->host hot reload). Less interesting on
   localhost but real if the user mis-configures bind.

The asset is the routing layer: tricking the host into delivering a
plugin's reply to the wrong realm, or into invoking a command the
caller is not authorised to invoke.

## Why it changes the landscape

Most desktop frameworks treat IPC as plumbing. The Chromium team
treats it as a security boundary - mojo has been hardened for fifteen
years and there are still parser bugs. Tauri's IPC is simpler but
the JSON parsing surface remains. Carbon should treat the wire as
hostile from byte 0.

## Implementation in Carbon

### Authentication

Today the protocol begins with a Hello frame and proceeds to invoke.
Add: a per-session HMAC over every frame after handshake, keyed by a
session key derived at handshake.

For the TS<->host pipe, both ends are local processes the host
spawned; the simplest authentication is a shared secret embedded in
the pipe's connection token (Windows: a server-only impersonation
SID; Unix: SO_PEERCRED check that the peer pid is the spawned
runtime). For the host<->plugin pipe in tier 2, derive a session
key via a Noise IK handshake using the plugin's signing key - the
host learned the plugin's public key at install time.

Concretely:

- Handshake: Noise_IK_25519_ChaChaPoly_SHA256.
- Frame format additions: 16-byte Poly1305 tag at end of frame; 8-byte
  monotonic nonce in frame header; reject duplicate or out-of-order
  nonces.
- Session keys rotate on every reconnect; no key reuse across
  sessions.

This kills the "attacker writes a forged frame to the pipe" class.

### Replay protection

Monotonic nonces in the frame header serve as both AEAD nonce and
sequence number. Receiver maintains the highest-seen nonce and
refuses anything not strictly greater. A reconnect bumps the
session id, so old frames cannot replay across sessions.

### Canonical encoding

MessagePack has multiple ways to encode the same value (int 0 as
positive fixint or as int8 zero). Canonical encoding chooses one.
Reject every alternative on decode. Why: a parser differential
between sender and receiver - or between two receivers - is the
classic exploit (cf. JSON SmuggleEncoding, pkcs7 padding bugs).

Recommend: write a strict Carbon-MsgPack decoder that:

- Rejects integer encodings wider than necessary.
- Rejects str8 for ASCII strings (use fixstr or str16/32).
- Forbids ext types except those Carbon defines (extension type 0
  = handle id, type 1 = capability ref, etc.).
- Rejects duplicate keys in maps.
- Rejects depth > 64.
- Rejects size > 16 MiB per frame (matches the existing limit).
- Rejects keys that are not strings (no integer-keyed maps).
- Rejects non-UTF-8 bytes in strings.

Treat any decode error as fatal for the connection.

### Capability passing instead of name passing

Today an `Invoke` frame carries `addr: "<plugin>::<command>"` - a
string. The receiver looks up the command, checks the capability,
dispatches. This is name-based dispatch. Refactor toward
capability passing:

- The host hands the JS realm a typed proxy at startup, not a list
  of strings. The proxy carries a handle id per command.
- The wire frame carries the handle id, not the name.
- Lookup is array-indexed and constant-time; no string parsing.

Beyond performance, this kills entire bug classes: typo-squatting in
command names, namespace confusion (`plugin1::cmd` vs `plugin2::cmd`
when one plugin is malicious), and case-insensitive comparison
mistakes.

### Handle translation

Handle ids are not the same across address spaces. The host
maintains a per-realm and per-plugin translation table; an id of 7
in the JS realm is not id 7 in plugin A. The translation layer
verifies that the handle is owned by the calling realm before
dispatch - a plugin cannot pass a handle id it never received and
have it resolve to another plugin's resource.

### Fuzzing the parser

The decoder is the single most concentrated security surface. Treat
it like Chromium's mojo:

- libfuzzer harness on every public decode entry (`decode_invoke`,
  `decode_reply`, `decode_event`, etc.).
- Coverage-guided fuzzing in CI per PR.
- Honggfuzz nightly runs.
- Every crash is a regression test in the corpus.
- Add `cargo afl` for path-coverage where libfuzzer plateaus.

### Backpressure and DoS

The protocol must handle the case where one side stops reading. A
plugin that floods the host with events at line rate must not OOM
the host. Implement bounded mpsc per direction; drop with
explicit `Backpressure` event when the queue is over a high-water
mark. Document the policy.

### Cancellation

The current frame set includes `Cancel`. Verify cancellation does
not leak resources: a cancel after the receiver started processing
should mark the pending future and not resume. Test under fuzz.

### Devtools loopback (host<->host)

The host<->host channel uses TCP loopback today. Loopback is not
authenticated by the OS, only protected from off-host. Apply the
same Noise handshake as the plugin channel; reject connections that
do not authenticate.

## Costs

- Per-frame HMAC + nonce: 16 + 8 bytes overhead, ~50 ns of crypto on
  modern AES-NI / NEON. Invisible.
- Strict canonical decoder: maybe 10% slower than a permissive
  decoder. Frames are small; acceptable.
- Capability passing: faster than string lookup, slightly more code.
- Fuzzing infra: ongoing CI cost.

## Failure modes

- A bug in the strict decoder rejects a valid frame and breaks the
  app. Mitigation: extensive corpus, version negotiation, dev-mode
  warning that surfaces decoder rejections.
- A handle-id translation bug routes a reply to the wrong realm.
  Mitigation: type the table, gate behind a `RealmId` newtype, fuzz
  the translation layer specifically.
- A nonce-window bug allows replay (e.g. nonce stored as u32 wraps).
  Mitigation: use u64 nonces and never wrap; rotate session keys
  long before exhaustion.
- A user runs the devtools port without the auth handshake (legacy
  mode); add it as a release blocker rather than an opt-in.

## Prior art

- *Chromium mojo* - the production reference. Defines a strict
  message format, fuzzed continuously, types are language-bound to
  prevent confusion. Read the security-paper "Modeling and
  Implementing the Chromium Sandbox."
- *Capability NaCl handles* - Native Client passed capability
  references as opaque integers in IPC; same shape as proposed.
- *macOS XPC* - sends typed messages over mach ports; OS authenticates
  the peer.
- *D-Bus* - cautionary tale; the parser has a long CVE history. Be
  stricter than D-Bus.
- *Cap'n Proto* - explicit capability protocol with a strict schema.
  Could replace MessagePack if the team decides on schema-first.
  Pros: native handle support, faster decode, fuzz-amenable.
- *Noise Protocol Framework* - the canonical handshake design used
  by WireGuard, Lightning Network, Signal. IK pattern fits Carbon.
- *JSON RPC + JSON-Schema validation* in Tauri / VS Code - the
  permissive analog Carbon should improve on.

## Concrete recommendations

1. Add a strict canonical MessagePack decoder; reject every form
   that has a more compact equivalent. Fuzz it.
2. Apply Noise IK handshake on every IPC channel; rotate keys per
   session; HMAC every frame.
3. Replace string-keyed dispatch with capability handles in v2 of
   the wire protocol; deprecate the string path.
4. Per-realm handle translation table; type with `RealmId` newtypes.
5. Bounded queues with explicit backpressure events; document and
   test the limits.

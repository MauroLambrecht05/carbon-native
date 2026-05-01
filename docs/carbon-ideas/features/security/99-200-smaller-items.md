# 99 - 200+ Smaller Security Items

A scannable checklist. Every item is concrete and actionable. Total
count: 210, grouped by category. Numbers are stable; do not renumber on
add/remove (use letters: 47a, 47b, etc.).

## Build pipeline (15)

1. Pin every Cargo dep to an exact version *and* its `Cargo.lock` SHA256; audit hash drift in CI.
2. Run `cargo deny check advisories bans licenses sources` on every PR; fail the build on any error.
3. Run `cargo audit` on a daily schedule against committed `Cargo.lock`; open issues automatically.
4. Vendor every dep before release (`cargo vendor --locked`); sign the vendor tree.
5. Reject PRs that change `Cargo.lock` without an accompanying review of the diff against the upstream tag.
6. Build on ephemeral CI runners with no persistent disk and no network egress except to allowlisted registries.
7. Strip the build environment of every secret except the artefact-publishing token; signing keys live elsewhere.
8. Use `cargo-binstall` or hash-pinned downloads for any binary tooling; never `curl | sh`.
9. Forbid `proc-macro` deps not on a vetted allowlist; review every macro line by line on add.
10. Run `cargo geiger` and treat any new `unsafe` outside the allowlist as a build break.
11. Generate SBOM (CycloneDX or SPDX) per release; attach to GitHub release; serve at a stable URL.
12. Sign release artefacts with Sigstore cosign; publish to Rekor transparency log.
13. Reproducible builds: bit-identical artefacts across build hosts; document the verification recipe.
14. Forbid `build.rs` from making network calls or invoking arbitrary subprocesses; lint with `cargo-acl` or equivalent.
15. Lock the rustc and cargo versions per release in `rust-toolchain.toml`; do not float.

## Rust source hygiene (15)

16. `#![forbid(unsafe_code)]` per module; allowlist only `core/` modules where `unsafe` is reviewed and justified.
17. Enable `clippy::pedantic` and `clippy::nursery`; treat warnings as errors in CI.
18. Forbid `unwrap()` and `expect()` outside tests; lint with `clippy::unwrap_used`.
19. Forbid `unsafe { transmute(_) }`; require `bytemuck` traits with derive-validated invariants.
20. Forbid raw pointer dereference outside the FFI shim layer.
21. Run `miri` on the unsafe core crate every PR; CI fails on UB.
22. Run `cargo-mutants` weekly on the security-critical core; investigate every surviving mutant.
23. Disable `Debug` derive on any struct holding a `Secret<T>`; lint with a custom clippy rule.
24. Use `secrecy::Secret<T>` for tokens, keys, passwords; require `expose_secret()` to read.
25. Wrap third-party errors at module boundary; never `?`-propagate `reqwest::Error` etc. across crates.
26. Forbid `std::process::Command::new(...).env(...)` of any name matching `*KEY*`, `*TOKEN*`, `*SECRET*`.
27. Use `#[non_exhaustive]` on every public enum the host returns; future-proofs against panics on new variants.
28. Newtype every ID, path, URL; forbid raw `String` and `PathBuf` across module boundaries.
29. Use `tempfile::NamedTempFile` not `tempdir + name`; the former handles cleanup and TOCTOU correctly.
30. Run `cargo-careful` builds in CI to catch unsoundness in `unsafe` code via tightened sanity checks.

## JS engine / QuickJS specifics (15)

31. Set per-realm stack limit to 256 KiB; fail startup if smaller stack is requested.
32. Set per-realm heap limit to 64 MiB default; configurable down for plugin sandboxes, never up without consent.
33. Set GC trigger to a tunable bytes-allocated threshold; run GC at idle, not on the hot path.
34. Disable `eval` and `Function(...)` in plugin and untrusted realms; expose via capability only.
35. Freeze primordials at realm init: `Object.freeze(Object.prototype)` etc.; use SES-style lockdown.
36. Round `Date.now()` and `performance.now()` to 1 ms in untrusted realms; deny `SharedArrayBuffer`.
37. Pre-compile bytecode at build time; sign and verify before load; never parse text JS at startup.
38. Disable QuickJS's BigDecimal extension unless explicitly enabled per app; small attack surface reduction.
39. Audit every host function exposed via `rquickjs`'s `JsFunction`; make sure none take raw pointers.
40. Validate every value crossing the JS-Rust boundary against a schema; do not assume types.
41. Limit string allocations per realm: cap individual string size at 16 MiB to prevent DoS.
42. Audit QuickJS's regex implementation; add per-call wall-clock timeout to defeat ReDoS.
43. Disable JSON parsing recursion past N=1000 levels; replace with iterative parser if needed.
44. Forbid `Atomics.wait` exposure in realms not declaring `concurrent` capability.
45. Track every native handle (FD, pointer) given to JS; mark with finaliser that releases on realm teardown.

## Plugin ABI / dlopen (15)

46. On Windows, always use `LoadLibraryEx` with `LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS`; defeats DLL planting.
47. On macOS/Linux, set RPATH to `$ORIGIN/lib` and `DYLD_LIBRARY_PATH` empty; never fall back to system dirs.
48. Verify each plugin's signature *before* `dlopen`; abort if signature missing or invalid.
49. Pin plugin ABI version in the manifest; refuse to load on mismatch with a clear diagnostic.
50. Hash the plugin file at install time; re-hash and verify on every load (catches local tampering).
51. Limit plugin to one statically-known entry symbol; reject plugins exporting unexpected symbols.
52. Set plugin process resource limits (CPU, memory, FD count) before `exec`.
53. Run plugins under `sandbox-init` profile (macOS), `seccomp-bpf` (Linux), `AppContainer` (Windows).
54. Drop all capabilities not declared in the manifest before plugin entry runs.
55. Pass capabilities by handle (integer token in a host-owned table), never by name or pointer.
56. Use a versioned struct for plugin entry; size-prefixed with explicit `magic` field; reject mismatches.
57. Plugin manifest is signed by plugin author and counter-signed by Carbon team for marketplace plugins.
58. Diff capabilities on plugin update; require user re-consent for any addition.
59. Refuse to load a plugin whose modification time is after the signature's countersignature timestamp.
60. Keep an audit log of every plugin load, with hash and capability set; surface in user UI.

## IPC protocol (10)

61. Length-prefix every frame; reject frames > 4 MiB by default.
62. Authenticate every frame post-handshake with HMAC-SHA256 over a session key.
63. Use canonical encoding (deterministic field order) to defeat parser differentials.
64. Refuse messages whose declared length doesn't match the actual deserialized size; drop the channel.
65. Replay-protection: include a monotonic 64-bit counter per direction; reject drops or duplicates.
66. Rotate session keys on reconnect; never reuse a session key across handshakes.
67. Fuzz the IPC parser continuously with `cargo-fuzz`; require every issue to land before the parser ships.
68. No allocations during message parsing past a fixed budget; bound-check every length field before alloc.
69. Reject messages with unknown opcodes — never "ignore unknown for forward compat" in security contexts.
70. Run a chaos monkey that injects malformed bytes into the IPC stream during tests.

## Permissions / capability model (10)

71. Capability tokens are non-forgeable opaque integers; the host's table is the source of truth.
72. Capabilities are not transferable across realms; each realm has its own table.
73. Time-scoped capabilities expire and must be re-issued; default expiry 5 minutes for ambient ops.
74. Manifest declares the maximal set; runtime grants a subset based on user consent and operation.
75. Denied permission produces a structured error with the exact missing capability id, never a generic 403.
76. Auditor can dump the capability table at any time; useful for support and forensics.
77. New capability strings require a code review by the security team; the set is not user-extensible at runtime.
78. Capabilities are revocable — host can revoke a token; the next op fails closed.
79. Every public host API takes a `&Capability` argument explicitly; absence is a compile error.
80. Capability name strings are interned; comparison is integer equality, not string equality.

## Network / TLS (15)

81. TLS 1.3 minimum; refuse 1.2 and below in production builds.
82. Use `rustls` over `openssl` and `native-tls`; smaller surface, memory-safe, audited.
83. Pin operator certificates for update, telemetry, and license channels; do not use OS root store.
84. Pinning supports rotation: pin a list of allowed cert hashes, not a single one; rotate on a known schedule.
85. HSTS preload for all operator-controlled domains; set `Strict-Transport-Security: max-age=31536000; includeSubDomains; preload`.
86. Disable session tickets (TLS 1.2) and 0-RTT (TLS 1.3) for any non-idempotent request.
87. Use ALPN to require HTTP/2 or HTTP/3; reject HTTP/1.1 fallback for operator endpoints.
88. Validate certificate transparency: require SCTs on every operator cert.
89. Refuse cipher suites without forward secrecy: ECDHE only, never RSA key exchange.
90. Refuse weak signature algorithms: RSA < 2048, ECDSA P-256 minimum, prefer Ed25519.
91. Verify hostname against SAN, not CN; reject CN-only certs as a matter of policy.
92. Set `tcp_keepalive` to 60s; idle connections that hold tokens get closed promptly.
93. Use `hickory-dns` for DNS; avoid `getaddrinfo` blocking on a hung resolver.
94. DoH/DoT for sensitive lookups (update channel); fall back only after announcing to user.
95. Disable IPv6 source routing options at the socket level; refuse RH0 headers in any inbound channel.

## Crypto primitives (10)

96. Use AES-256-GCM or ChaCha20-Poly1305; nonce is a 96-bit counter, never randomised, never repeated.
97. Use Ed25519 for signatures unless ecosystem mandates ECDSA P-256; never RSA for new code.
98. Use HKDF-SHA256 for key derivation; one master key, many subkeys, each scoped to a context string.
99. Use Argon2id for password hashing with memory cost ≥ 64 MiB and parallelism = 2; tune per release.
100. Use `subtle::ConstantTimeEq` for any equality compare on secret material.
101. Use `ring`, `RustCrypto`, or `dalek-cryptography` — never hand-rolled.
102. Use `getrandom` for the master CSPRNG seed on every platform; verify with `getrandom_uninit` available.
103. Generate 128-bit nonces with rejection sampling for randomness contexts; document the failure rate.
104. Rotate every long-lived key on a documented schedule; expose a CLI to rotate ad-hoc on suspected compromise.
105. Document the cryptographic agility plan: how to swap a primitive when the academic literature breaks one.

## Storage / filesystem (10)

106. Open files with `O_NOFOLLOW` on Unix to defeat symlink races; equivalent flags on Windows.
107. Use `openat`/`renameat` relative to a directory FD held open by the host; eliminates path-prefix TOCTOU.
108. Set file permissions to `0600` on Unix and equivalent ACLs on Windows for any secret-bearing file.
109. Refuse to operate on a path whose realpath traverses outside the app's data directory.
110. Use SQLite WAL mode with `synchronous=NORMAL` for performance; `synchronous=FULL` for transactional secrets.
111. Encrypt the SQLite file with SQLCipher when storing tokens; key from OS keystore, not on disk.
112. Mark sensitive files with `noatime` mounting hints (Linux) and equivalents to reduce metadata leakage.
113. Use file content hashing for integrity, not modification time; mtime is trivially forgeable.
114. Refuse to follow filesystem-supplied executable bits when loading plugins; verify signature instead.
115. On macOS, set `MD_RDM` mode for cache files (don't index); avoids Spotlight metadata leakage.

## Memory / allocator (10)

116. Use `mimalloc` or `scudo` as the global allocator; both have hardening and quarantine options.
117. Enable scudo's `MaxAllocationsPerSizeClassPerThread` quarantine; protects against UAF in the host.
118. Set `MALLOC_CONF=abort_conf:true,prof:false` (jemalloc) to fail loud on misuse, no profile leakage.
119. Pre-touch the heap with a 4 MiB allocation in `main()`; reduces page-fault jitter at first frame.
120. Use `MADV_DONTDUMP` (Linux) on regions holding secrets; excluded from coredumps.
121. Use `mlock` (or `VirtualLock`) on key material; verify rlimit allows it at startup.
122. Use `memfd_secret` (Linux 5.14+) for the master key cache; strongest memory isolation kernel offers.
123. Zeroize buffers on drop with `zeroize::Zeroizing`; verify with `cargo asm` that the optimiser preserves the writes.
124. Use guard pages around critical buffers (`mmap` with `PROT_NONE` neighbours) to catch overruns.
125. Never `unsafe { from_raw_parts(p, len) }` without validating `p` is from a known allocator and `len` is bounds-checked.

## Concurrency / threading (8)

126. Use `tokio::task::Builder::new().name(...)` and audit thread-name leakage in error messages.
127. No global mutable state; all state lives in an actor or behind a `Mutex` with documented lock order.
128. Run `loom` model checker on the IPC and capability core paths; CI fails on data-race detection.
129. Drop privileges and capabilities on worker threads before they call into untrusted code.
130. Set `prctl(PR_SET_NO_NEW_PRIVS)` on Linux at startup; prevents `setuid` binary execution from any child.
131. Cancel-safety: every `async fn` that holds a capability must be cancel-safe or wrapped in a guard.
132. Bound every channel; unbounded channels are a DoS amplifier.
133. Use `parking_lot::Mutex` over `std::sync::Mutex`; smaller, faster, no poisoning surprises.

## Side channels (8)

134. Round all user-facing timer APIs (`performance.now`, `Date.now`) to 1 ms in untrusted realms.
135. Deny `SharedArrayBuffer` in untrusted realms; it enables thread-counter timing.
136. Use constant-time crypto via `subtle` and the RustCrypto suite; audit every comparison of secret bytes.
137. Compile with `--target-cpu` baseline that has no Spectre-vulnerable features (where possible).
138. Verify at startup that the OS has retpoline / eIBRS enabled; warn user if not.
139. Add jitter to network requests on telemetry uploads; don't fingerprint by timing.
140. Use cache-line alignment (`#[repr(align(64))]`) on hot atomics; reduces false sharing and one timing channel.
141. For high-security crypto operations, isolate to a dedicated thread with affinity; reduces co-tenant cache attacks.

## Updates / distribution (8)

142. TUF root keys held offline by ≥ 5 humans in different jurisdictions; threshold of 3 to sign.
143. Anti-rollback counter persisted in TPM NVRAM; reject updates with lower counters.
144. Distribution channels (stable/beta/dev) signed with separate keys; cross-channel downgrade is also rollback.
145. Publish artefact hashes to Sigstore Rekor; transparency monitor flags divergence within 1 hour.
146. Reproducible builds verified by independent third party before each release; release blocked on mismatch.
147. Update download via TLS 1.3 with cert pinning; verify signature *after* download, *before* execution.
148. Staged rollout: 1% → 10% → 100% over 48 hours; halt automatically on crash-rate spike.
149. Publish a public revocation log; signed by the same root keys; clients fetch on every update check.

## Telemetry / privacy (8)

150. Off by default; first-run consent dialog with three independent toggles (crash / aggregate / trial).
151. No persistent identifier; every upload uses an ephemeral ID generated per session.
152. Differential privacy on probes that need per-event granularity; document epsilon per probe.
153. Strip filesystem paths to `/home/<user>/x` form before any logging or upload.
154. Crash dumps redacted on-device before upload (stack memory, register pointer values, heap regions).
155. Cert-pin the telemetry endpoint; refuse to upload if pin fails (no fallback to system roots).
156. Upload over a daily randomised batch window, not on next launch; defeats timing fingerprint.
157. Server-side retention: 90 days for crashes, 18 months for aggregates; aggregate-and-delete schedule audited.

## Logging / errors (8)

158. Log redaction filter scrubs filesystem usernames, URL query strings, and any value implementing `Secret`.
159. Truncate log lines at 256 bytes by default; configurable, but loud.
160. Forbid `Debug` impl on types holding sensitive data; lint enforces.
161. Wrap every external error type at module boundary with a Carbon error type; hand-write `Display`.
162. Set `panic = "abort"` in release; faster, smaller, less leaked context on crash.
163. Disable backtrace capture by default in release; require `RUST_BACKTRACE=1` opt-in.
164. Set `RLIMIT_CORE = 0` at startup on Unix; suppresses coredumps that would leak memory.
165. Audit log entries themselves are append-only; protected from tampering by the same process that wrote them.

## Random / time (6)

166. Master CSPRNG: `getrandom(2)` on Linux/macOS; `BCryptGenRandom(BCRYPT_USE_SYSTEM_PREFERRED_RNG)` on Windows.
167. Reseed CSPRNG on `fork()` (Linux pre-5.18) and after long idle; mitigates fork-handle and stale-state attacks.
168. Never use system time for security decisions; use a monotonic clock for token expiry.
169. Validate any incoming timestamp against `now ± 5 minutes`; defeats trivially old replays.
170. Use `time::Instant` not `std::time::SystemTime` for latency measurements; SystemTime can go backwards.
171. Pin a known-good NTP source for systems that need wall-clock sync; reject responses outside an expected drift.

## Parsers / inputs (10)

172. Use `serde` with `deny_unknown_fields` for every config and IPC message; unknown fields are errors.
173. Set hard limits on every variable-length field at the schema level; bounded by sense, not by `usize::MAX`.
174. Fuzz every parser exposed to untrusted input continuously; cargo-fuzz integration in CI.
175. Use `quick-protobuf` over `prost` if you need varint resilience; verified-parser variants exist.
176. For binary formats, prefer formats with explicit framing and integrity (Cap'n Proto, FlatBuffers) over ad-hoc.
177. Refuse JSON/MessagePack at depth > 32; bounded recursion is a hard limit.
178. Validate UTF-8 explicitly on every byte buffer that becomes a string; never `from_utf8_unchecked` on untrusted bytes.
179. Use `unicode_normalization` to NFC-normalise any string used for permission decisions; defeats homograph attacks.
180. URL parsing: use `url::Url` and validate scheme allowlist; never accept arbitrary `data:`, `file:`, or `javascript:`.
181. Path parsing: refuse `..`, refuse absolute paths, refuse drive letters in API inputs unless explicitly allowed.

## Renderer (Skia) (8)

182. Run image and font decoding in a dedicated low-privilege thread; isolate decoder bugs from the rest.
183. Cap maximum decoded image dimensions (e.g., 16384 × 16384) to prevent memory blowup on hostile content.
184. Cap maximum SVG path complexity (vertex count, nesting depth) before rendering.
185. Disable Skia's network font fallback; pin the font search path to a bundled font directory.
186. Use Skia's `SkData::MakeFromFileName` over `MakeFromFD`; clearer ownership and lifetime.
187. Run a Skia parser fuzzer against a corpus of malformed PNG/JPEG/WebP/SVG; CI gate on regression.
188. Validate shader inputs at compile time (statically known); do not accept user-supplied shader code in untrusted realms.
189. Isolate the GPU process when supported by the platform; renderer compromise should not be host compromise.

## Fonts / images / assets (6)

190. Bundle a single curated font set; do not load fonts at runtime from arbitrary user directories.
191. Reject TrueType files with malformed `cmap`, `glyf`, or `loca` tables before passing to the rasterizer.
192. Strip EXIF and other metadata from user-uploaded images before storage; defeats accidental geolocation leakage.
193. Use a content-addressed asset store; the asset name is its SHA-256 hash, integrity verified on load.
194. Reject images larger than the smallest screen dimension by 4× without an explicit "I am huge" capability.
195. For audio assets, decode to a sandboxed worker thread; cap sample rate and bit depth at known-sane values.

## Platform integration (15)

196. macOS: hardened runtime, library validation enabled, no `com.apple.security.cs.allow-unsigned-executable-memory`.
197. macOS: ship app-sandbox-enabled by default; declare every entitlement with justification in the docs.
198. macOS: notarise every release; staple the ticket; verify with `spctl -a -vv` in CI.
199. macOS: set `kSecAttrAccessibleWhenUnlockedThisDeviceOnly` on Keychain items; no iCloud sync.
200. Windows: AppContainer for the plugin process tier; set capabilities explicitly at process creation.
201. Windows: enable CFG (Control Flow Guard) and CET (Shadow Stacks) at link time; verify with `dumpbin /headers`.
202. Windows: use Credential Manager via `wincred.h` for token storage; never `regedit` for secrets.
203. Windows: set `IMAGE_DLLCHARACTERISTICS_HIGH_ENTROPY_VA` and `DYNAMIC_BASE` for full ASLR coverage.
204. Linux: bubblewrap or systemd-namespace for plugin process; mount `/tmp` as tmpfs scoped to the plugin.
205. Linux: set `prctl(PR_SET_DUMPABLE, 0)` to suppress coredumps for processes holding secrets.
206. Linux: use `landlock` (kernel 5.13+) to restrict filesystem access at process startup, beyond seccomp.
207. Linux: drop all capabilities at startup with `capset`; verify `/proc/self/status` shows zeros.
208. Linux: set `RLIMIT_NOFILE`, `RLIMIT_NPROC`, `RLIMIT_AS` to documented sane values; reject excess at startup.
209. Linux: refuse to run if the kernel does not have SMEP, SMAP, KPTI enabled (read `/proc/cpuinfo` flags).
210. All platforms: store TPM/Secure-Enclave attestation chain locally and refuse downgrade if a previous launch had stronger attestation.

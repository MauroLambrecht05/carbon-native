# 12 — Permissions and Security Architecture

The permission system is the user-visible artefact of Carbon's security posture. It must be expressive enough to model what apps actually do, opaque enough to defend against malicious code, and clear enough that users can give informed consent.

---

## D-110 — Permission model

**Decision.** Capability-based, role-based, or ACL?

**Options.**
- **Capability-based** (current): unforgeable handles to specific objects/actions.
- **Role-based**: actor has roles, roles map to permissions.
- **ACL**: each object lists who can do what.
- **Hybrid**.

**Deep dive.**

Role-based access is the corporate IT model: nice for organisations, wrong for desktop apps. ACLs require object enumeration and don't compose. Capability-based access — where holding a capability *is* the permission — is the natural fit for a process-isolated app.

Capabilities have three properties: unforgeable (can't be derived from the name alone), transferable (can be passed across boundaries), and revocable (host can invalidate). Carbon's runtime issues integer tokens to host APIs; token presence is the proof of permission. No string comparison, no ambient authority, no "is the user an admin" question.

This matches the design already in the manifest layer (`@needs("fs:read:assets")`): the *manifest* names what's wanted; the *runtime* hands out tokens; the *check* is integer-table lookup.

**Verdict.** **Capability-based, manifest-static + runtime grant.**

**Confidence.** High. **Rank.** ★★★★★

---

## D-111 — Granularity

**Decision.** Per-API, per-domain, or per-action?

**Options.** Coarse buckets ("network access"); per-API ("HTTP GET to a host"); per-instance ("this socket to this host").

**Deep dive.**

Coarse buckets are user-friendly but overpermissioning is the rule, not the exception (everyone clicks Allow). Per-API is precise but overwhelming in the UI. Per-instance is mostly invisible but requires a UI vocabulary for displaying it.

The right answer is fine-grained internally, with named groups for UX. The manifest declares fine-grained needs ("fs:read:~/Documents/Carbon", "net:tcp:api.example.com:443"); the consent UI groups them into recognisable buckets ("Read your Documents folder", "Network access to api.example.com").

This is what iOS and Android have converged on. The technical model is fine-grained; the human-facing model is grouped.

**Verdict.** **Fine-grained internally, named groups for UX.**

**Confidence.** High. **Rank.** ★★★★

---

## D-112 — OS sandbox

**Decision.** Which OS sandboxing primitives back the capability model?

**Options.** None (capability-only); seccomp+landlock (Linux); AppContainer (Windows); sandbox-exec (macOS); all.

**Deep dive.**

The capability model is in-process; an attacker who escapes the runtime (memory corruption in the host) is outside its scope. OS-level sandboxing is the second layer.

Each platform has its own:
- Linux: seccomp-bpf for syscall filtering; landlock for filesystem.
- Windows: AppContainer for restricted tokens, integrity levels, capability SIDs.
- macOS: sandbox-exec / app sandbox profile (`.sb` files).

Carbon must apply all three, configured from the same manifest. The manifest declares "I need to read ~/Documents"; the build pipeline emits a Linux landlock ruleset, a Windows AppContainer manifest, and a macOS sandbox profile that all express the same constraint.

This is non-trivial. The reward is that an in-process compromise still cannot reach files outside the manifest's scope.

**Verdict.** **All three platforms, manifest-derived.**

**Confidence.** Medium. **Rank.** ★★★★

---

## D-113 — Policy compilation

**Decision.** When are sandbox policies compiled?

**Options.** Runtime (read manifest, apply); build-time (emit per-OS profiles); hybrid.

**Deep dive.**

Runtime compilation is flexible but error-prone — every host must parse the manifest and emit OS-specific calls. Build-time is the right answer: the build pipeline reads `@needs` decorators, the manifest, and the static permission usage, then emits a self-contained sandbox profile for each target OS, signed alongside the binary.

The runtime then *attests* at boot that the OS sandbox is in place; if it isn't (e.g., the kernel doesn't support landlock), the runtime refuses to start (or starts in a documented degraded mode after warning the user).

**Verdict.** **Build-time per-OS profiles; runtime attestation.**

**Confidence.** Medium. **Rank.** ★★★★

---

## D-114 — Capability delegation

**Decision.** Can a holder pass a capability to a callee?

**Options.** No delegation; full delegation; scoped (call-tree only).

**Deep dive.**

No delegation is too restrictive: the JS layer needs to call into Rust which calls into a plugin; if capabilities can't pass, every layer needs explicit permission for everything.

Full delegation is too permissive: a malicious plugin that gets a capability can stash it for later use beyond its current operation.

Scoped delegation — the capability lives only for the duration of the call tree — matches the intent. Held in a stack-based context object; not storable; not transmissible. Implementable cleanly with Rust lifetimes.

**Verdict.** **Scoped to call tree; not storable.**

**Confidence.** Medium. **Rank.** ★★

---

## D-115 — Audit log

**Decision.** Are capability checks logged?

**Options.** No logging; sampled; comprehensive append-only.

**Deep dive.**

Logging every check is expensive and noisy. Logging none defeats forensics. Sampled is the middle ground: log all *failures* (interesting events) and a 1% sample of successes; emit a hash chain so log tampering is detectable.

Append-only with hash chain is the forensics-grade requirement. The cost is one hash per log line (~50 ns). The gain is that an attacker who reaches the log file cannot remove evidence without breaking the chain.

**Verdict.** **Append-only, hash-chained, all failures + 1% sample of successes.**

**Confidence.** Medium. **Rank.** ★★

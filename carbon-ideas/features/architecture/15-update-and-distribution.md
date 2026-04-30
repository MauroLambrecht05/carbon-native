# 15 — Update and Distribution

Updates are the long-term security mechanism. A bug found today is patched only if the update channel is fast, reliable, and tamper-resistant.

---

## D-140 — Update protocol

**Decision.** TUF, Sparkle, or custom?

**Options.**
- **TUF** (The Update Framework): role-separated, threshold-signed metadata.
- **Sparkle** (macOS-only): simple, mature.
- **Custom signed channel**: full control.

**Deep dive.**

TUF is the gold standard for software update security. Five role keys (root, targets, snapshot, timestamp, mirrors) separate concerns; the root key is offline; the snapshot key rotates frequently; targeted attacks are contained by the snapshot consistency requirement.

Sparkle is good but macOS-specific and not as resistant to compromise.

A custom protocol with Ed25519 signatures works but reinvents wheel; TUF's threat model is more carefully thought through than what a small team can match.

**Verdict.** **TUF.**

**Confidence.** Medium. **Rank.** ★★★★

---

## D-141 — Delta strategy

**Decision.** Full replace, delta patches, or both?

**Options.** Full replace; bsdiff/zstd patches; both.

**Deep dive.**

Full updates are simple but expensive: every release is a 10–50 MB download for the user. Delta patches (bsdiff against the previous version) reduce that to 1–5 MB.

The cost is more state on the server (multiple deltas per release) and more complexity in the client (apply patch, verify result hash). bsdiff produces small patches; zstd compresses them further.

The right approach: deltas as the primary path; full replace as fallback when the user is too far behind or the delta is missing. Always verify the post-patch artefact hash matches the expected (signed) hash.

**Verdict.** **bsdiff/zstd patches with full-replace fallback.**

**Confidence.** Medium. **Rank.** ★★★

---

## D-142 — Signing

**Decision.** Ed25519 only, or layered with Sigstore?

**Options.** Ed25519 only; Ed25519 + Sigstore; X.509 only.

**Deep dive.**

Ed25519 is the right primary. Fast, modern, no dangerous parameter choices.

Sigstore adds transparency: every signed artefact is logged in Rekor, a public append-only log. Anyone can monitor and detect a divergent signature. This is a real defence against compromised signing keys.

**Verdict.** **Ed25519 + Sigstore Rekor optional but recommended.**

**Confidence.** High. **Rank.** ★★★

---

## D-143 — Install timing

**Decision.** When does an update apply?

**Options.** Force install on download; prompt on next launch; background install + restart later; A/B partitions.

**Deep dive.**

Forcing install interrupts users; prompting on launch creates "remind me later" fatigue. Background download + apply on next launch is the modern pattern: the new version is staged in the background; the next time the user starts the app, they get the new version with no UI prompt.

A/B partitions (Android-style) are the strongest model: write the new version to a parallel slot; switch atomically; rollback by switching back. Overkill for desktop; consider for v3.

**Verdict.** **Background download, prompt on next launch (silent if same major).**

**Confidence.** High. **Rank.** ★★

---

## D-144 — Rollback

**Decision.** How does a user recover from a bad update?

**Options.** Manual reinstall; A/B partition; automated rollback on crash.

**Deep dive.**

Manual reinstall is the lazy answer; users won't do it correctly. A/B partition (keep two installations, switch atomically) is the right answer: if the new version crashes within the first N launches, switch back automatically.

A/B costs disk space (~2× installation). Worth it for reliability.

**Verdict.** **A/B partition with crash-counted auto-rollback.**

**Confidence.** Medium. **Rank.** ★★★

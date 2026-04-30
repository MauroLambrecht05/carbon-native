# Channels and rollouts

This is a feature brief, not a CHOICE. The shape is settled by the archive's DIST-1 commitment (`_archive/00-triage-synthesis.md§5.F`) and by the open sub-question already answered in `_archive/00-triage-synthesis.md§5.iv` ("`stable` + `beta` for v1.0; add `nightly` only when there's a real audience for it"). What's left is to write down what channels mean operationally, how `--rollout N` percentage gating works against a small but real installed base, how updater key rotation composes with the manifest, and how the rollback / yank verbs interact with channel state. None of this exists today; it's all v1.0 work that follows the basic updater protocol from `updater-protocol.md`.

The summary up front: two channels at v1 (`stable` and `beta`); each channel has its own signed manifest at a separate URL; `--rollout N` percentage-gates each new release using stable installation-id hashing so a developer can stage a release across N% of users before committing 100%; updater key rotation lives inside the manifest's `keyring` field with cross-signed validity windows so a key can be retired without forcing every user to re-install; `carbon publish rollback` reverts the channel manifest to point at a previous version; `carbon publish yank` writes a stop-list entry that running clients honour. Together those four mechanisms — channel split, rollout gating, key rotation, rollback/yank — are how a developer running carbon-native in production responds to "we shipped a release and discovered a problem an hour later." Without them, the only response is a frantic full-channel re-publish, which is exactly the scenario that turns a small bug into a multi-day outage.

## Channels at v1: stable and beta only

A channel is an independent update track with its own audience, its own manifest URL, and its own version trajectory. A user (or an installation, more precisely) is pinned to one channel; it sees only manifests for that channel; it never auto-migrates between channels. Channel selection is a deliberate user action, surfaced in app settings (and toggleable through `carbon.toml [updater] default_channel = "stable" | "beta"` for the build-time default).

Why two and not three (or four, or one): the question is "what's the smallest set of channels that gives developers a real beta-testing path without imposing operational cost they can't sustain at v1 audience size?" One channel means there's no separation between "release this to everyone" and "release this to a small group of testers first" — every release has to be production-quality on first push, which is unrealistic for any developer who isn't shipping at Microsoft scale with months of internal QA. Three channels (stable + beta + nightly) imposes a continuous-release expectation: nightly only matters if there's an audience pulling builds nightly and reporting issues. Carbon-native at v1 has no audience; a `nightly` channel would be a manifest that nobody downloads, with the developer paying the operational cost (CI matrix, signing per night, manifest publication) for nothing. Per the archive's open-question resolution, **nightly is deferred until there's an audience for it.** The bar is something like "a community of >100 active beta testers asks for an earlier channel"; until then, two channels covers the real shape.

The two channels:

- **`stable`**: the production release. What an end user installing for the first time gets. What the "default" `carbon.toml [updater] default_channel = "stable"` configuration picks up. Released roughly biweekly to monthly per app; gated through the rollout machinery; never a release-candidate.
- **`beta`**: pre-release builds opted into by users who want to help test. Released more often than stable (could be weekly or per-feature). The implicit contract with beta users is "we may ship things that break; please report issues." A bad beta release that crashes for users is regrettable but not a production incident; a bad stable release is.

Each channel has its own manifest URL. Per Tauri's templated-URL convention (`{{target}}/{{arch}}/{{current_version}}` placeholders), the carbon-native shape is:

```
https://updates.example.com/myapp/{{channel}}/latest.json
```

Where `{{channel}}` is filled in at runtime by the kernel based on the installation's pinned channel. So the actual fetched URLs are `https://updates.example.com/myapp/stable/latest.json` and `https://updates.example.com/myapp/beta/latest.json`. Putting the channel in the path (rather than the filename) is the convention Tauri 2 adopted; we adopt it for compatibility, and because it makes adding `nightly` later a one-segment change rather than a manifest-format renegotiation.

The two manifests are signed by the same updater key (or, post-rotation, by keys in the same keyring). They're separate URLs but they share signing infrastructure. A developer running `carbon publish app --channel beta` writes to the beta manifest only; `--channel stable` writes to the stable manifest only. There is no atomic "promote beta to stable" operation at v1 — promoting means running `carbon publish app --channel stable --version <X>` against an artifact that's already been built for the beta version. The build artifact itself is identical between channels; only the manifest differs.

What this means for a developer: a typical release flow looks like "publish to beta on Monday with `--rollout 100` (small audience, no need to stage), watch for issues for a few days, then publish to stable on Thursday with `--rollout 10`, and ramp the rollout percentage up across the following days." The two-channel model gives a developer a place to stage builds before they touch the production audience without paying the cost of a third release tier nobody asked for.

## Per-channel manifest format

The manifest at each channel URL is a superset of the basic shape from `updater-protocol.md`. The fields that channels add or modify:

```json
{
  "version": "1.2.3",
  "pub_date": "2026-04-29T10:30:00Z",
  "notes": "Bug fixes and performance improvements.",
  "channel": "stable",
  "min_version": "1.0.0",
  "rollout": 30,
  "keyring": {
    "primary": "MCowBQYDK2VwAyEA...",
    "secondary": "MCowBQYDK2VwAyEB...",
    "secondary_signed_by_primary": "RWQf6LR...base64...",
    "validity_window_days": 365
  },
  "platforms": {
    "windows-x86_64": { "signature": "...", "url": "...", "sha256": "..." },
    "darwin-aarch64": { "signature": "...", "url": "...", "sha256": "..." },
    "darwin-x86_64": { "signature": "...", "url": "...", "sha256": "..." },
    "linux-x86_64":  { "signature": "...", "url": "...", "sha256": "..." }
  }
}
```

`channel` is the channel name as a string. The running kernel cross-checks this against its own pinned channel and refuses to apply a manifest whose `channel` field doesn't match — defense-in-depth against a developer accidentally publishing the beta artifact at the stable URL. `min_version` is the intermediate-hop gate (an older client can't skip directly from 0.9 to 1.2.3 if 1.0.0 is required as a stop). `rollout` is the percentage gate (next section). `keyring` is the rotation mechanism (later section). `platforms` is the per-target artifact map from the basic protocol.

The manifest is itself ed25519-signed; the signature lives in a sidecar file at `latest.json.sig` (the same minisign-format we use for artifacts). The kernel fetches both, verifies the manifest signature against its embedded keyring, then proceeds to artifact verification.

## `--rollout N` percentage gating

A developer publishes a new version. They have evidence it works on their laptop; they have evidence it works in CI. Both of those are biased samples — neither covers the long tail of OS configurations, locales, hardware, and edge-case usage patterns the real installed base contains. The mitigation is staged rollout: ship the new version to a small percentage of users first, watch the failure rate (manually or via opt-in crash reporting), expand the percentage if the rollout looks healthy, halt and revert if it doesn't.

The mechanism. The published manifest carries a `rollout` field as an integer 0–100. The running kernel hashes a stable per-installation identifier together with the new version string, takes the hash modulo 100, and compares against the rollout value. If the hash bucket is below the rollout percentage, the installation gets the new version; otherwise it keeps running the previous version until the rollout reaches 100% (or until the manifest is updated to expand the bucket).

```
bucket = SHA256(installation_id || version_string)[0:4] mod 100
if bucket < rollout:
  apply update
else:
  remain on current version, re-poll later
```

The properties that this design has to satisfy:

**Stability per installation across polls.** A given installation must consistently get the same answer ("you're in the rollout bucket" or "you're not") across multiple polling cycles for the same version. Otherwise a user could be in the rollout bucket on Monday, see the new version, skip out of the bucket on Tuesday, see the manifest reverted to "no update," and ping-pong. The hash includes the version string, so the answer is stable per (installation_id, version) pair; once a user is "in" for 1.2.3, they're in for 1.2.3 forever — they don't fall back out as the rollout expands or contracts. This is critical: the `--rollout N` flag controls who joins, not who leaves.

**Independence across versions.** A user who got 1.2.3 in the first 10% bucket should not be forced into the first 10% bucket for 1.2.4. The hash includes the version string, so the bucket assignment is fresh per version; there's no "always-the-canary user" bias. Some users will get unlucky and be in the rollout bucket for several consecutive versions; statistically, that's no worse than random chance.

**Determinism without server-side state.** The server-side infrastructure (the manifest endpoint) doesn't track which user got which bucket. Bucket assignment is computed entirely client-side, given the installation_id (which the client already has) and the version string (which the manifest provides). This matters because the manifest endpoint is a static file in object storage (S3, R2); it doesn't run code; it can't run code. Client-side computation is the only viable design.

**Privacy: the installation_id leaks only to the client itself.** It's never sent to the manifest endpoint. The manifest endpoint sees an HTTP GET; the client computes the bucket; the client decides locally whether to download the artifact. The artifact endpoint, when contacted, sees only the artifact request — the rollout percentage decision happened client-side and is invisible upstream.

The installation_id is generated on first launch and stored locally (in the `userdata/` directory per `ab-rollback.md`'s on-disk layout). It's a UUID, randomly generated, never transmitted. Per `00-the-frame/what-we-are-not.md`, carbon-native has no first-party telemetry; the installation_id is purely a local construct for rollout bucketing. If a user uninstalls and reinstalls, they get a new installation_id and re-roll their bucket assignment; this is acceptable because the rollout mechanism's purpose is to randomly sample the installed base, not to identify specific users.

The rollout flow:

```
day 0: carbon publish app --channel stable --version 1.2.3 --rollout 10
       → 10% of stable users get 1.2.3; 90% stay on 1.2.2
day 1: developer checks crash-reporting plugin (if any), inspects user reports
day 2: carbon publish app --channel stable --version 1.2.3 --rollout 50
       → manifest's rollout field updates to 50; another ~40% of users now in
       → users already in (the original 10%) stay in; no oscillation
day 4: carbon publish app --channel stable --version 1.2.3 --rollout 100
       → all users now in
```

Each `carbon publish app` with the same version and a higher rollout percentage rewrites only the manifest's `rollout` field, not the artifact URLs or signatures. The manifest is re-signed (because any field change invalidates the prior signature), uploaded atomically (write to `latest.json.tmp` then rename), and served. Clients re-poll on their next cycle and see the new percentage.

If something goes wrong mid-rollout, the developer reverses course. Two paths:

- **Halt and stay**: republish the manifest with the rollout reverted to its previous value. New users won't get the version; existing users in the bucket keep running it. Useful when the bug is minor and existing users aren't affected enough to warrant rollback.
- **Halt and rollback**: run `carbon publish rollback`, which republishes the manifest at the previous version. Existing users on 1.2.3 see "the latest version is 1.2.2" on their next poll and (via the A/B partition mechanism in `ab-rollback.md`) stay on whatever they currently have. New users get 1.2.2. Existing 1.2.3 users don't actively downgrade unless their A/B rollback triggers from crash-counting (which would then put them on 1.2.2 anyway). For the case where the developer wants to actively force users back, `carbon publish yank 1.2.3` is the harder action.

The default rollout percentage when `--rollout` is omitted is 100. We don't gate by default, because the developer should opt into staged rollout deliberately — a hidden default like "5% on first publish" silently adds a staging step the developer might not want. Explicit is better than implicit, especially for distribution.

## Updater key rotation via cross-signed keyring

The updater's signing key is the highest-value key in the carbon-native distribution chain: it gates every running installation's update path. A leak of this key means an attacker can ship arbitrary updates to every user, and the only mitigation is "rotate the key, push a kernel update with the new public key, hope every running installation updates before the attacker exploits the leak." That kernel-update-then-recover sequence is broken: if the attacker has the key, they can ship a manifest that *prevents* the legitimate rotation from reaching users. The classical fix is in-place rotation via cross-signed keys, which is the mechanism we adopt.

The shape. The manifest's `keyring` field carries up to two public keys: the primary (the one currently signing manifests) and an optional secondary (a new key being introduced for rotation). The secondary key is "cross-signed" by the primary — that is, a signature by the primary key over the secondary key's bytes is included in the manifest. A running client trusts the primary directly (it's embedded in the kernel binary at build time) and trusts the secondary because the primary has cross-signed it.

```json
"keyring": {
  "primary": "MCowBQYDK2VwAyEA...",
  "secondary": "MCowBQYDK2VwAyEB...",
  "secondary_signed_by_primary": "RWQf6LR...base64-of-ed25519-signature-of-secondary-bytes-by-primary...",
  "validity_window_days": 365
}
```

The rotation flow:

1. **Day 0 (status quo)**: only `primary` is set; manifests are signed by primary. Clients verify against primary.
2. **Day 1 (introduce secondary)**: `carbon signer rotate` generates a new keypair (the secondary). The developer publishes a manifest with both keys in the keyring; `secondary` is now the new key, signed-by-primary so clients learn about it. Manifests are still signed by primary — clients accept either signature, but primary is what's currently used.
3. **Day 31 (switch signing to secondary)**: after the validity window the developer wants for "all clients have seen the keyring change," they switch the active signer to secondary. Manifests are now signed by secondary; primary is still in the keyring as a fallback. Clients accept either; secondary is active.
4. **Day 365 (retire primary)**: a year later, the developer publishes a manifest with only secondary in `keyring` (no primary, no cross-sig). Clients that haven't fetched a manifest in a year and have only the embedded primary are now stuck — they can't verify the new manifest. This is acceptable because clients that haven't checked in for a year are presumed dead or offline; they need a manual reinstall anyway.

The validity_window_days field is a recommendation to clients about how long to retain the previous key in their cache after seeing it removed. It's not strictly enforced — the kernel verifies whatever's in the manifest's keyring at fetch time — but it documents the developer's intent. Default 365 days; configurable per app.

What this buys: rotation without forced reinstall. A leaked key (or a routine planned rotation) becomes a manifest update plus a few weeks of waiting, not "every user must download a new kernel binary." The kernel's embedded primary key is the trust anchor; the manifest carries the chain of trust forward via cross-signed keyring entries.

What this costs: the kernel must be willing to trust a new public key learned from a manifest that's signed by the old one. This is a security-sensitive design choice: an attacker who compromises the primary key can introduce an attacker-controlled secondary, then sign manifests with the secondary — at which point the developer's legitimate rotation is lost. Mitigation: the kernel logs every keyring change to its app log directory, and the app developer is responsible for monitoring those logs (or instrumenting their own crash-reporting plugin to surface "new key seen" events). This isn't bulletproof — a compromised key is still a compromised key — but it bounds the failure mode to "the attacker can keep their access, but rotation away from them is detectable."

The deeper defense (Sigstore Rekor as a transparency log per `updater-protocol.md`'s Option C/v2 path) closes more of this gap. At v1, the cross-signed keyring is the practical compromise: better than "every key change is a kernel rebuild" but worse than "every key change is publicly logged to an append-only Merkle tree." The v2 path is the upgrade.

The CLI verb. `carbon signer rotate` (per `01-cli/signer-and-publish.md`) is the entry point. It generates a new keypair, cross-signs the new pubkey with the old privkey, updates the local key state, and prints the new keyring JSON for inclusion in subsequent manifests. The next `carbon publish app` picks up the new keyring. The developer can also manually edit the keyring (e.g., to retire a key after a long validity window) but the CLI verb covers the common path.

## `carbon publish rollback`

Per `01-cli/signer-and-publish.md`, `carbon publish rollback` reverts the channel manifest to point at the previous version. This is *channel-level* rollback — the manifest now advertises the older version as latest — distinct from the per-user A/B rollback in `ab-rollback.md` (which is what catches a crashing new version on the user's machine).

The flow:

1. Developer runs `carbon publish rollback --channel stable`.
2. The CLI fetches the current channel manifest, identifies the previous version (from the manifest's history, or by re-fetching the prior version's metadata from the publish destination).
3. The CLI generates a new manifest pointing at the previous version, with a fresh `pub_date`, the same `rollout` (or 100, since rolling back is usually meant to reach all users immediately), and all the prior version's signatures.
4. The new manifest is ed25519-signed by the active updater key.
5. The new manifest is uploaded atomically (write `latest.json.tmp`, then rename to `latest.json`).
6. Running clients see "the latest version is now N-1" on their next polling cycle. Clients already on N stay on N (the manifest doesn't downgrade them); clients still on N-1 stay on N-1; new installs get N-1.

Channel rollback is a soft action — it stops the bleed of new users onto the bad version, but it doesn't actively repair existing installations. For that, the per-user A/B rollback in `ab-rollback.md` (crash-counted) does the heavy lifting locally, and `carbon publish yank` (next section) does the heavy lifting remotely.

The rollback target version. By default, the previous version. Configurable via `--to <version>` if the developer wants to roll back further (e.g., 1.2.3 was bad, 1.2.2 was also subtly bad, roll back to 1.2.1). This is rare but the option exists.

What rollback does *not* do: it does not delete the bad version's artifacts from object storage. The artifacts at `https://updates.example.com/myapp/1.2.3/...` remain accessible — somebody who has cached the URL can still download them. This is intentional: deletion is a separate, more dangerous action; rollback is reversible (the developer can re-publish the rolled-back version as latest if they want), deletion is not. A developer who wants to remove the bad version's bytes from object storage runs `carbon publish delete <version>` (a separate CLI verb not detailed here).

## `carbon publish yank`

The harder action. `carbon publish yank <version>` writes a stop-list entry that running clients honour. Per `ab-rollback.md`'s stop-list endpoint design, the kernel polls a stop-list URL alongside the manifest URL, and a yanked version triggers either a silent rollback (if a previous slot is available) or a recovery dialog (if not).

The yank flow:

1. Developer runs `carbon publish yank 1.2.3 --channel stable`.
2. The CLI fetches the current stop-list, adds 1.2.3 (with reason text and timestamp), re-signs the stop-list with the active updater key, uploads atomically.
3. The CLI typically also runs `carbon publish rollback --channel stable` so new users don't continue installing the yanked version. (Rollback and yank are usually paired; `--auto-rollback` flag on `yank` does both in one step.)
4. Running clients fetch the stop-list on their next cycle (within 24 hours by default) and react: silent rollback to previous slot, or recovery dialog if no previous slot.

The stop-list format:

```json
{
  "channel": "stable",
  "updated_at": "2026-04-29T11:45:00Z",
  "yanked": [
    {
      "version": "1.2.3",
      "reason": "Crashes on launch on Windows 11 23H2 with localised UI",
      "yanked_at": "2026-04-29T11:30:00Z",
      "rollback_to": "1.2.2"
    }
  ]
}
```

Hosted at `https://updates.example.com/myapp/{{channel}}/stop-list.json`, signed at `https://updates.example.com/myapp/{{channel}}/stop-list.json.sig`. Same key infrastructure as the manifest; same threat model.

`reason` is a string the kernel can surface to the user when showing the recovery dialog (when no previous slot is available). It's not a security signal; it's user-facing text. `rollback_to` is an optional version pointer for the per-user rollback path: if set, the kernel rolls back to that specific version rather than the slot-immediately-prior. This matters when a developer wants to skip a chain of bad versions ("yank 1.2.3, 1.2.4, and 1.2.5; roll users back to 1.2.2").

What yank does NOT do: yank does not delete the bad artifact from object storage; somebody bypassing the stop-list (running an offline kernel that's never seen the stop-list, or a kernel from before the stop-list polling existed) can still install and run the yanked version. Yank is a remote signal, not a deletion. The stronger action is "publish a manifest with `min_version` set above the yanked version, so even offline kernels that re-online refuse to run the yanked version." This is conventionally part of the yank flow (the next-version manifest published after the yank typically bumps `min_version`); we don't enforce it but we document it as the recommended pattern.

Yank's signature requires the same updater key as everything else, so an attacker who can yank versions has already compromised the signing key — at which point they can do worse things than yank legitimate versions. The stop-list is a remote kill-switch under the same trust assumption as the rest of the updater.

## Where the channel manifests live

The published-destination is configurable per `01-cli/signer-and-publish.md` (`[publish.destination]` in `carbon.toml`). For documentation and the kitchen-sink demos, we need a default that works out of the box. The realistic options are S3, Cloudflare R2, GCS, GitHub Releases, or an HTTP filesystem.

For v1, the recommended default is **S3 or R2**: object storage with public read, atomic put-via-rename, low cost, well-documented authentication. Cloudflare R2 specifically has the appeal of zero-egress-cost which matters for projects with significant download volume (every user re-downloading the manifest hourly is a non-trivial bandwidth bill on S3). GitHub Releases works for small projects but has rate limits and doesn't support the kind of atomic-rename semantics that the manifest update needs (a stale manifest is published until the next push completes, which is a small TOCTOU window we'd rather avoid). GCS is fine and shaped identically to S3.

The CLI doesn't pick for the developer; the developer configures `[publish.destination]` and we shell out. But the documentation worked example uses R2 (or S3) because it's the path where everything works without surprises.

## Cross-references

- **`updater-protocol.md`**: the manifest format and signature shape that this file's channel and rollout machinery operates on.
- **`ab-rollback.md`**: the per-user A/B rollback that complements channel-level rollback. Stop-list polling lives there; this file describes how stop-list entries are produced.
- **`code-signing-cloud-hsm.md`**: the signing pipeline that produces the artifacts the manifests reference, and the `signCommand` passthrough that makes per-channel signing operationally identical.
- **`01-cli/signer-and-publish.md`**: the `carbon publish app --channel`, `carbon publish rollback`, `carbon publish yank`, and `carbon signer rotate` verbs. The user-facing CLI surface that drives this work.
- **`04-security-and-capabilities/code-signing-strategy.md`**: the in-binary `.carbon_sig` runtime verification that runs on every kernel boot. Cross-signed keyring rotation in this file shares its key infrastructure with the broader code-signing strategy.
- **`installer-formats.md`**: per-channel artifacts use the format committed there (NSIS / MSI / `.app`+`.dmg` / AppImage / `.deb`).

## Open sub-questions

1. **Beta-to-stable promotion: a separate verb or just `--channel stable` again?** Today the design is "build once, publish twice" — the same artifact gets re-published with a different `--channel` flag. An alternative is `carbon publish promote --from beta --to stable --version 1.2.3`, which copies the artifact references atomically without rebuilding. Saves a few minutes per release; arguably worth doing in v1.5.
2. **What's the rollout-percentage granularity?** Today the design is integer percentages 0–100. Could be sub-percentages (0.0–100.0) for very large user bases. Lean: integer 0–100 at v1 because the user base isn't large enough for sub-percentage staging to matter; revisit if a customer needs finer granularity.
3. **Does the rollout bucket include the OS/arch in the hash?** Today no — the bucket is computed from `installation_id || version_string`. Including OS/arch would let a developer roll out per-platform (e.g., "ship to 100% of macOS but only 10% of Windows initially"). Lean: out of v1 because the use case is rare and the manifest format gets messier. Revisit if multi-platform staged rollouts become a real ask.
4. **Cross-channel migration: can a user move from beta to stable without reinstalling?** Today: yes, a settings change rewrites the pinned channel and the next polling cycle picks up the new channel's manifest. The interesting case is when a beta user has a higher version than stable (beta is on 1.3.0-beta.5, stable is on 1.2.3); switching channels would conceptually downgrade. The kernel's anti-rollback counter (per `04-security-and-capabilities/`) refuses to install a lower version, so the migration silently fails until stable catches up. Document this clearly.
5. **Stop-list TTL or never-expire?** Today the stop-list is append-only — once a version is yanked, it's permanently yanked. An alternative is to give yank entries an expiration (after which the kernel ignores them), so an old yanked version that later gets a separate fix-via-different-channel doesn't permanently block. Lean: append-only at v1, simpler; revisit if the stop-list grows large enough that fetching it becomes a non-trivial network cost.

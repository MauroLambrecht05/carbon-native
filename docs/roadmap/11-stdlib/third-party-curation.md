# Third-party curation

This is a feature brief for the steady-state stewardship of the carbon-native plugin ecosystem once external authors start shipping plugins. It covers what we provide (a curated index, eventually trust badges, eventually verification flows) and — equally importantly — what we deliberately do not provide (a SaaS marketplace with accounts, uploads, billing, and the operational shape of a registry-as-a-service).

The shape of this question is downstream of `03-plugin-system/marketplace-shape.md` (which owns the *mechanism* by which plugins are distributed and resolved). This file is about the *human* layer on top: which third-party plugins do we vouch for, how do we surface that, how do we keep it from rotting, and what does carbon-native commit to doing vs leaving to the ecosystem.

## The shape of "ecosystem stewardship"

A stewarded ecosystem is one where a developer evaluating "should I use carbon-native for my next project" can trust that:

1. The first-party plugins (`first-party-plugins.md`) cover the core needs.
2. The third-party plugins they might reach for have a way to be discovered.
3. Among those third-party plugins, there's some signal for which ones are trustworthy and which are abandoned, malicious, or incompetent.
4. None of that requires them to read npm comments, GitHub stars, or rely on word-of-mouth.

A non-stewarded ecosystem is what npm became — anything goes, finding the right package is folklore, and security depends on no-typo-squatting being lucky. The carbon-native goal is to do more than npm without becoming Tauri's marketplace either, which has its own shape of problem (a single index, one team gating it, no community-led signals).

The middle path is: a curated index that the carbon-native team maintains, with a small, principled set of badges that mean specific verifiable things, with no SaaS infrastructure until the ecosystem genuinely needs one (which won't be until v3+ if ever).

## What ships when

The phasing is deliberate. We ship the minimum that lets the ecosystem function at v1.0, then add curation signals as the ecosystem grows enough to make them meaningful.

### v1.0 — `carbon plugin add` works against URLs and hashes

Already settled in `03-plugin-system/`. At v1.0, a third-party plugin author publishes their plugin as a signed tar bundle, hosts it somewhere stable (their domain, GitHub Releases, S3), and developers install it via `carbon plugin add https://author.example.com/my-plugin.tar?sha256=abc...`. The hash makes the install reproducible; the signature (covered in `03-plugin-system/`) attests to the author.

There's no curated index at v1.0. Discovery is "the author told you about it" — a blog post, a tweet, a conference talk, a GitHub readme link. This is the same model as Go modules in their first years, before pkg.go.dev existed. It works, in a basic way, and it's what we should ship without trying to do more.

The reason for not doing more at v1.0: there are no third-party plugins yet. Curating a directory of zero plugins is busy-work. The first six months of v1.0 are about external authors discovering whether they can write plugins at all; we shouldn't be operating a marketplace before there's a market.

### v1.5 — the curated index

By v1.5, if the v1.0 ABI commitment is real and external authors are shipping plugins, there will be enough of them that "find a plugin for X" becomes a real question. That's the moment to ship a curated index.

The index is a static file — JSON — listing the plugins that the carbon-native team has reviewed enough to point at without reservation. For each plugin, the index records:

- Name (`@author/plugin-name` shape, but no enforced namespace).
- Author and contact.
- Source URL (GitHub, GitLab, etc.).
- Latest stable version.
- Distribution URL (where the signed tar lives).
- One-line description.
- Capability surface (the union of capabilities it declares).
- Categories / tags (`fs`, `network`, `ui`, `dev-tools`, etc.).
- Whether it's in the curated set (boolean) — and if not, why not (could just be "not yet reviewed" rather than "rejected").

The index is hosted at a stable URL (`https://carbon-native.example.com/index.json` or similar). It's served as a static file from a CDN; no backend, no database, no API. Updates come via PR to the carbon-native repo; the index is rebuilt and redeployed on merge.

The CLI integration: `carbon plugin search <query>` queries the index, returns matches. `carbon plugin info <name>` shows the index entry. `carbon plugin add <name>` resolves the name through the index to the URL+hash and installs.

What the index is NOT:

- **Not a complete registry of every plugin.** Plugins not in the index can still be installed via URL+hash. The index is a curated subset, not a gatekeeping mechanism. An external author whose plugin we haven't reviewed yet can still ship; their users just install via URL.
- **Not a search engine.** The query is "starts-with" or "contains" against name and tags. No full-text search, no relevance ranking, no recommender. Keep it simple; if the index grows past 200 plugins, revisit.
- **Not a place to host plugins.** The index points at where the plugin lives; it doesn't store the plugin bytes. That's the plugin author's job and is what we want — distributed hosting reduces our operational surface and reduces the typosquatting risk.

The curation work itself: the carbon-native team reviews each plugin proposed for the index by reading the source, checking the capability surface is reasonable, verifying the build is reproducible (or at least that the published artifact matches what the source produces), and checking the author's identity is confirmable. No formal audit, no security guarantee — just enough that we'd say "yes, this is a real plugin written by a real person and the capabilities it declares are what it actually uses."

The intent is roughly the level of vetting that Awesome-X lists do (Awesome-Rust, Awesome-Python). Lightweight, opinionated, human-reviewed, no SLA.

Effort: about 1 week of plumbing for the index format + CLI integration. Then ongoing review work as plugins are submitted — probably 1–2 hours per plugin reviewed, ~5 plugins per month at a guess, so 5–10 hours per month of stewardship cost. Not zero, but tractable.

### v2 — trust badges

By v2 (per `production/v2/11-ecosystem-maturity.md§11.3`), the index gains trust badges. These are small machine-checkable claims that surface in `carbon plugin info` and on the index's web view (if there is one).

The badges:

- **First-party** — published by the carbon-native team. Reserved for `@carbon/*`-namespace plugins. Not for third parties.
- **Verified author** — the author's identity is confirmed via DNS verification on the domain that hosts the plugin's distribution URL (i.e., the plugin lives at `https://author.example.com/...` and a TXT record at `author.example.com` points at the plugin's signing key). This is the Go-modules / sigstore pattern for "this plugin is from who it says it's from."
- **Audited** — a security audit has been performed. Links to the audit report. The audit is performed by a third party (we don't audit ourselves; that defeats the point). This is high-effort and rare; few plugins will have this.
- **Reproducible build** — the published artifact matches what the source code produces, verified by re-running the build from a clean tree. This catches "the source on GitHub is fine but the binary contains malware." Setting up reproducible builds for plugins is some authoring discipline; we provide the tooling.

What badges DON'T mean:

- "Verified author" doesn't mean the plugin is bug-free or trustworthy. It just means the author isn't impersonating someone else.
- "Audited" doesn't mean every version is audited. It means the version that was audited had its findings reviewed. Subsequent versions inherit nothing.
- No badge means "safe to install." All badges together don't mean "safe to install." Badges are signals, not guarantees. The capability declaration is the actual security boundary; badges are about provenance and quality, which are separate.

The risk per `production/v2/11-ecosystem-maturity.md`: false sense of security from badges. Mitigation: the badge definitions are public, the falsifiability of each is documented, and the docs are explicit that no badge is a security guarantee. We are not certifying anything; we are surfacing claims that are individually verifiable.

Effort for v2: 2–3 weeks of plumbing for the badge schema, the verification automation (DNS check, reproducible-build runner), and the CLI / index UI integration. Then ongoing operational cost as plugins request verification.

### v3+ — only if needed: a real marketplace

If at v3 the ecosystem has hundreds of plugins, real authors making real money, real abuse vectors, real legal exposure (someone publishes a plugin that ships malware in v0.4 and disappears) — then maybe we ship a real marketplace. Accounts. Authenticated uploads. Audit trail. Takedown process. Maybe billing. Maybe a hosted registry that stores the plugin bytes.

This is a different shape of business. It's an operational commitment (uptime SLA on the registry), a legal commitment (DMCA process, takedowns), and a financial commitment (storage and bandwidth at scale). It's also — and this is important — a scope creep that turns carbon-native from "a desktop app framework" into "a desktop app framework AND a SaaS company." Most projects that go down this path regret it.

We are not committing to v3 marketplace. We are committing to *not* committing to it until the ecosystem makes it inarguably necessary. The v1.5 curated index plus v2 badges should be enough for the foreseeable future.

If we do eventually ship a marketplace, it's because the ecosystem is big enough that the static-index model is breaking under its own weight, AND the team has the capacity and appetite to operate a registry. Both conditions have to be true. Either one alone doesn't justify the build.

## What we deliberately do not do

A few things that come up in marketplace conversations and that we're not doing, ever or for a long time:

**A registry that hosts the plugin bytes.** We don't store plugin binaries. The author hosts them. This is an operational discipline — npm hosting all the bytes is what created the typosquat-takedown nightmare, the supply-chain liability, and the ongoing storage cost. Authors hosting their own bytes is what Go modules and Deno do, and it works.

**A web UI that lets authors "publish" by uploading.** The index is a JSON file in our repo. Authors propose entries via PR. This makes the curation explicit and reviewable. It also forces authors to be GitHub users with a real identity, which is a useful first filter.

**Account-based auth.** No carbon-native accounts. No login. No `carbon login`. The CLI doesn't talk to a server that knows who the user is. Per `01-cli/command-surface.md`, this is non-negotiable: "we are not a cloud service. There is no carbon account."

**Download counts as a signal.** npm shows downloads-per-week. People treat them as a quality signal. They're not — bots, CI, mirroring all inflate the numbers. We don't surface download counts in the index. If we surface anything popularity-shaped, it's "GitHub stars" because GitHub already does the counting and we just embed it; we don't host our own metric.

**Sponsored / paid placement.** No. The index is alphabetical, with optional category filters. There is no "promoted" tier. We don't take money for placement; we don't run ads. This rules out a future where carbon-native is paid by plugin authors to feature their plugins, which is a category of business we're not building.

**Per-plugin reviews/ratings.** No. Reviews on package registries are a known sewage problem (review-bombing, fake reviews, brigading). The signal is the curation badge or absence thereof; everything else is too noisy to be useful.

These constraints are not arbitrary. Each of them, once added, creates a new operational and moderation surface that grows over time. Saying no early is much cheaper than saying yes and then trying to control the consequences.

## How we handle bad actors

Despite the constraints, some level of moderation is inevitable as soon as an index exists.

**Typosquatting.** A plugin named `@carbon/plugin-fs` published by someone other than the carbon-native team. The mitigation: `@carbon/*` is a reserved namespace; the index refuses to list anything starting with `@carbon/` from a non-team author. The reservation is enforced by the index's PR review, not by a registry constraint (we don't run a registry).

**Malware.** A plugin in the index turns out to ship a payload. The response: remove from the index immediately. Add a `revoked` entry that lists the specific version and a reason. The CLI checks the revoked list on every install and refuses to install revoked versions. This is a feature we'd add at v1.5 alongside the index.

**Dispute / takedown.** Someone claims a plugin infringes on their thing, or is otherwise improper. Without legal infrastructure (which we said we don't have), the response is: the index PR is reverted, the plugin is removed from the curated set, the dispute happens between the parties via their actual hosting (GitHub, etc.). We don't take the bytes down because we never had them.

**Author abandonment.** A plugin in the index hasn't seen a release in 18 months and the author isn't responding. The mitigation: add a `stale` flag to the index entry, surfaced in `carbon plugin info`. The plugin still works; users are just told it's not actively maintained. After 36 months, drop from the curated set.

**Capability inflation.** A plugin that asks for `fs.read: paths=["**"]` (everything) when it only needs `fs.read: paths=["./config.json"]`. The mitigation: index curation reviews capability surfaces; plugins that wildcard unnecessarily get a soft rejection ("please scope this and resubmit"). This is the cultural mechanism by which the capability system actually pays off (per `00-the-frame/§Bet 4`).

These are operational policies, not technology. Each is cheap to enforce as long as the index is small. They get expensive at scale; that's why we don't commit to operating at scale.

## Cross-references

The mechanical layer this depends on lives in `03-plugin-system/marketplace-shape.md`. That file owns the question of how plugins are *resolved* (URL+hash, signature verification, version pinning); this file owns how plugins are *discovered* and *trusted*.

The capability surface that the curation reviews depends on lives in `04-security-and-capabilities/`. The badges (specifically "verified author" and "reproducible build") have technical dependencies on `09-distribution-and-updater/cross-compilation.md` (the build had to be reproducible enough for verification) and `04-security-and-capabilities/signing.md` (the signature scheme).

The first-party plugin set in `first-party-plugins.md` is the quality floor for third parties. The index reviews implicitly compare against `@carbon/plugin-fs`'s level of polish; if a third-party plugin is significantly worse, it doesn't get curated.

`15-documentation-and-onboarding/` will eventually own a "writing your first plugin" guide that targets the curated-index submission flow as its closing step. That's coordination for v1.5.

## What this looks like in practice for an external plugin author

Walking through what shipping a third-party plugin to the curated index looks like:

1. **v1.0 days:** author writes a plugin against the v1 ABI, signs it, hosts the tar bundle on their domain or GitHub Releases. Tells people about it. Users install via `carbon plugin add https://...?sha256=...`. Works fine but discoverability is "the author told you about it."

2. **v1.5 days:** author submits a PR to `carbon-native/carbon-native` adding their plugin to `index.json`. The carbon-native team reviews: skim the source, check the capability declarations, verify the URL is stable, verify the signature chain, look at the author's GitHub presence to confirm they're a real person. PR is merged or rejected with reasoning. If merged, the plugin appears in `carbon plugin search`.

3. **v2 days:** the same author can request the "verified author" badge by adding a TXT record at their domain (or signing a verification challenge with their GitHub identity, if we go that route). They can request "reproducible build" by ensuring their build process is reproducible and pointing at the build script. "Audited" is rare and authors arrange it themselves.

This is roughly the same level of friction as submitting to Awesome-X lists (low) or to Homebrew core (slightly higher). It's deliberately not as low-friction as `npm publish` because that low friction is what created npm's typosquat problem.

## What success looks like

By v2 — let's say 12–18 months after v1.0 ships — the goals are:

- **20–50 third-party plugins** in the curated index. Not 500 — 50 well-maintained plugins beats 500 abandoned ones.
- **Zero security incidents** traceable to a curated-index plugin. The index is the implicit promise that "if it's curated, we vouched for it." If we keep the bar high enough, the breach rate stays at zero.
- **Real adoption signal** — a non-trivial fraction of carbon-native apps ship with at least one third-party plugin. If the answer at v2 is "everyone uses only first-party plugins," the ecosystem hasn't formed and we should ask why.
- **No SaaS marketplace** — the static-index model is still working at this point. If we're feeling pressure to build a marketplace at v2, we re-examine; if it can wait to v3, defer.

If this picture holds, we have an ecosystem that's trustworthy without being centrally controlled, opinionated without being gatekept, and operational without being a SaaS.

## Open sub-questions

1. **Does the curated index live in the main carbon-native repo or its own (`carbon-native/index`) repo?** Main repo is simpler for v1.5; separate repo decouples the release cycle. Probably main repo, with a `cli/index.json` path; revisit if it becomes high-traffic.
2. **What's the appeal process for plugins rejected from the curated set?** A new GitHub issue, public discussion, eventual decision by the team. No formal SLA. This is fine until the volume gets out of hand.
3. **Who in the carbon-native team owns the index review queue?** This needs a designated owner; "the team" reviewing PRs rarely happens. Same problem as the first-party plugin maintainer ownership question in `first-party-plugins.md`.
4. **Do we surface any analytics on the index?** "How many plugins are curated this quarter?" "What categories are growing?" Public stats are nice; per-plugin stats are problematic. Public aggregate stats only.
5. **Do we federate with other ecosystems' indexes?** A "this carbon-native plugin wraps a Tauri plugin" cross-reference is plausible but probably unnecessary. Defer indefinitely.
6. **What happens if a plugin's hosting domain expires?** The plugin is still installable from caches and locked SHAs, but new installs fail. The CLI surfaces this as a clear error ("the URL for this plugin is unreachable"). The curated index entry can flag the plugin as `unreachable` if multiple users report it. Mostly a CLI UX issue, not a curation policy issue.
7. **Do we ship a "deprecated" / "use X instead" pointer for plugins that have successors?** Yes — the index entry can have a `superseded_by` field. This is cheap and useful as plugins evolve.

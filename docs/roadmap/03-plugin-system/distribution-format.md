# Choice: how does a plugin move from author to user?

A plugin author writes code on their machine; a user ends up running that code on theirs. Between the two is some quantity of bytes — possibly source, possibly compiled, possibly signed, possibly indexed in a registry — and a process of fetching, verifying, building if necessary, installing, and recording what was installed. This is the distribution format.

It sounds like an implementation detail. It's not. The shape we pick here decides whether plugin distribution is "every plugin author has to operate their own publisher infrastructure" or "every plugin author just runs `carbon plugin publish`." It decides whether `carbon plugin sync` in CI is reproducible or flaky. It decides whether anti-rollback works, whether signature verification is a single check or a chain, whether we have one trust root or many.

Two source documents disagree on the answer. `carbon-ideas/production/runtime-v1/04-plugin-distribution.md` proposes a full OCI-compatible HTTP API with publisher accounts, semver resolution, search endpoints, and yanks — essentially "npm for Carbon plugins." The triage in `_archive/00-triage-synthesis.md§1.2 SUB-1.2 (LOAD-3)` reaches the opposite conclusion: "Single signed tar bundle with multi-platform dylibs as the distribution unit. NOT npm-style per-platform packages. NOT a bespoke SaaS registry until v3+."

This document lays out three options for the format and the question for you to decide. **It does not pre-decide.** When you've chosen, tell me which option, and I'll wire it across `signing-and-trust.md`, the CLI's `plugin publish` and `plugin add` verbs, and the marketplace shape (which is a separate decision in `marketplace-shape.md` but depends on this one).

## What "distribution format" actually decides

There are five sub-questions hiding inside this one:

1. **Bundle shape.** Is the unit of distribution a single tarball containing multi-platform binaries, or is it npm-style — one package per platform with a metadata file linking them?
2. **Resolution mechanism.** When the user types `carbon plugin add carbon-clipboard`, what happens? URL+sha? git+rev? Lookup in a registry index? OCI-compatible HTTP API?
3. **Trust establishment.** Where does the plugin author's public key live? In the plugin manifest? In the app's `carbon.toml`? In a system-wide trust store? In a registry's TLS cert?
4. **Reproducibility.** Does the same `carbon-plugins.lock` produce the same bytes on `carbon plugin sync`? Or are versions resolved fresh each time?
5. **Operational footprint.** What does the plugin author have to do to publish? What does the carbon-native team have to operate? Where does the bandwidth bill go?

Each option below answers these five sub-questions differently.

## What carbon-native has today

There is no plugin distribution path. The four reference plugins live as `path = "../../packages/carbon-clipboard"` workspace dependencies in the carbon-native repo's own `Cargo.toml`. They're built with `cargo build --release` as part of the kernel's build pipeline. There is no signing. There is no install verb. There is no lockfile.

For a third-party plugin author today, the only path is "fork the carbon-native repo, add your plugin to the workspace, get carbon-native to merge your PR." That's not a plugin ecosystem; that's a contributor pipeline.

This means the entire distribution story is a greenfield decision. Whatever we pick will be the first thing third parties experience when they try to write a plugin.

## Option A: signed tar with multi-platform dylibs (the triage's recommendation)

The unit of distribution is a single tarball containing the manifest, all platform binaries, plus README and LICENSE:

```
carbon-clipboard-1.2.4.tar
├── plugin.toml
├── linux-x86_64.so
├── linux-aarch64.so
├── macos-aarch64.dylib
├── macos-x86_64.dylib
├── windows-x86_64.dll
├── README.md
└── LICENSE
```

Plus a sidecar signature file `carbon-clipboard-1.2.4.tar.sig` containing the ed25519 signature of the tar's sha256.

Resolution at v1: by URL+sha256 (recorded in `carbon-plugins.lock`) or git+rev. No registry. The user's `carbon.toml` looks like:

```toml
[plugins.carbon-clipboard]
url = "https://carbon.example.com/plugins/carbon-clipboard-1.2.4.tar"
sha256 = "8b9d3e..."
publisher = "carbon-org"

[plugins.my-internal-tool]
git = "https://github.com/acme/internal-tool"
rev = "v1.0.3"
```

The user's `carbon-plugins.lock` records what was actually fetched:

```toml
[plugins.carbon-clipboard]
version = "1.2.4"
source = "url"
url = "https://carbon.example.com/plugins/carbon-clipboard-1.2.4.tar"
sha256 = "8b9d3e..."
abi = "1"
signature = "RWQf6LR..."
publisher = "carbon-org"
permissions = [
  { kind = "clipboard.read", types = ["text/plain"] },
  { kind = "clipboard.write" },
]
```

`carbon plugin add <url>` fetches the tar, verifies the sha256, looks up the publisher's key (in `carbon.toml [publishers]` or system trust store), verifies the ed25519 signature, checks the ABI version against the host, writes the lockfile entry. `carbon plugin sync` is the CI variant: reads the lockfile, fetches each entry, verifies, but refuses to mutate the lock.

A v1.5 layer on top: a static-file registry index (`marketplace-shape.md`). Nothing about the bundle format changes; we just add a name-to-URL resolver in front of it.

**What it buys:**
- One unit of distribution. The author runs `carbon plugin publish`, gets a signed tar, uploads it anywhere (S3, R2, GitHub Releases, their own server, a USB stick handed over in a meeting). No npm account needed; no carbon-native infrastructure needed.
- Trivial reproducibility. The lockfile pins URL + sha256; `carbon plugin sync` either gets the same bytes or fails loudly.
- Multi-platform handled at the bundle level. The user's machine picks the right binary out of the tar at install. No "you tried to install the Linux package on Windows" failure mode.
- Verifying provenance is one ed25519 check. No cert chains, no TUF roles, no OIDC.
- Aligns with how `cargo install` from a tarball, `gh release download`, or `apt install` from a `.deb` actually work. Same mental model.
- The carbon-native team operates *no infrastructure* at v1. There's nothing to keep up. v1.5's registry index is a static JSON file behind Cloudflare Pages — nothing fancy.

**What it costs:**
- Bundle size. A single tar with all platforms is roughly 2–4× the size of a single-platform package. For a 200 KB clipboard plugin that's 600 KB on the wire. Acceptable; for a multi-MB plugin (an SQL plugin with all platforms) it's measurable.
- Discoverability. There's no `carbon plugin search`. Users find plugins via... what, GitHub? A docs page? Until the v1.5 registry index lands, discovery is informal.
- The "everyone who hosts a tar" property: there's no canonical URL for `carbon-clipboard@^1.2`. If carbon-org's bucket goes away, every app that pinned a URL there breaks. Mitigation: we recommend GitHub Releases (stable), HTTPS with a long-lived domain, etc. But it's the author's discipline to maintain their hosting.
- Auto-resolving "I want the latest 1.x" is harder. Without a registry, the user has to know the URL of the version they want; they can't just say `^1.2`.

**What comparable projects do:**
- **`cargo install --git`**: source-based equivalent. Reproducibility via `Cargo.lock`. No central registry needed.
- **GitHub Releases**: every Rust binary tool ever shipped (rustup, gh, hyperfine, etc.) — `curl https://github.com/.../releases/download/vX.Y/tool-platform.tar.gz`. The pattern.
- **Homebrew taps**: a `tap` is just a git repo with formula files; you `brew tap user/repo` to pull in the formula. No central registry for the tap itself.
- **Tailscale**: ships binaries via signed releases on their own infrastructure, no Tailscale-operated package manager.

**Effort to ship from current state:** medium. About 6 weeks per `_archive/00-triage-synthesis.md§5.C PLG-4`:
- Bundle format spec (tar layout, signature file location, sha256 calculation rules). 1 week.
- `carbon plugin publish` (build for each declared platform, bundle, sign, upload). 2 weeks.
- `carbon plugin add` (fetch, verify, lock, install). 2 weeks.
- `carbon plugin sync` (CI mode; refuse to mutate lock). 1 week.

## Option B: npm-style per-platform packages

The unit of distribution is one package per platform, with a metadata package that points at them. Same shape as `@esbuild/linux-x64`, `@esbuild/darwin-arm64`, etc., where `esbuild` itself is a thin wrapper that picks the right `optionalDependency` at install time.

```
carbon-clipboard@1.2.4 (the wrapper)
├── package.json (with optionalDependencies)
└── index.js / dispatch.toml

@carbon-clipboard/linux-x64@1.2.4
├── plugin.toml
├── linux-x86_64.so
└── ...

@carbon-clipboard/darwin-arm64@1.2.4
└── ...
```

Resolution via npm or a Carbon-specific registry. The user adds the plugin; the registry serves the wrapper; the package manager fetches whichever per-platform sub-package matches the user's OS+arch.

**What it buys:**
- Smaller download per user. Linux users only fetch the Linux package; Windows users only fetch Windows. For multi-MB plugins, this matters at install time.
- Familiar shape for JS-ecosystem developers. `@scope/package-platform` is what they expect.
- Maps onto npm directly if we want to use npm as the registry. Free infrastructure; established trust roots; existing CI tooling.

**What it costs:**
- Five separate packages to publish per release. The author has to set up cross-compilation + per-platform CI; failures in one platform's package are a partial-release state.
- Five separate sha256s and signatures to verify. The lockfile is more complex (an entry per platform per plugin).
- Cross-platform reproducibility is harder. The lockfile resolves to different bytes on different OSes by design — that's the whole point — but it means `carbon plugin sync` can't do "verify all platforms match" without fetching all platforms.
- Using npm as the registry means accepting npm's trust model (npm tokens, npm 2FA, npm yank rules), which is in many ways less rigorous than what we'd build ourselves.
- Operating our own per-platform registry is more infrastructure than v1 should ship.
- The "package not available for your platform" failure mode is real; users on FreeBSD or Linux ARM64 see install failures even when the plugin theoretically supports them but the author hasn't published a package.

**What comparable projects do:**
- **esbuild, swc, Sharp**: native npm packages with `optionalDependencies` per platform. The pattern works, but it's a JS-centric pattern adapted from "we're shipping native code through npm" — not native because it's the right native shape.
- **Cargo**: explicitly avoided this pattern. Crates have `cfg`-gated platform-specific dependencies; binaries are not generally distributed through Cargo.
- **Deno**: distributes plugins as URLs to `.so`/`.dylib`/`.dll`; not npm-shaped.

**Effort to ship from current state:** large. About 10 weeks. We'd be either operating our own multi-platform registry or building npm integration. Either way it's substantially more than option A.

## Option C: bespoke SaaS registry from day one

The full thing per `carbon-ideas/production/runtime-v1/04-plugin-distribution.md`. An OCI-compatible HTTP API hosted by us (or anyone — it's an open API). Publisher accounts. Search endpoints. Yank semantics. Mirror support. Static-file mirror generation for offline orgs.

Resolution by name + semver:

```toml
[plugins]
fs = "^1.2.0"                          # default registry
sysinfo = { registry = "ghcr.io/acme", semver = "^2" }
```

The CLI talks to the registry's `/v1/plugins/{name}/{version}` endpoints, gets metadata, fetches the artefact, verifies signature, etc.

**What it buys:**
- Full discovery story from day one. `carbon plugin search clipboard` returns results.
- Semver resolution. `^1.2` actually means something.
- Yank semantics. A publisher can pull a bad version and existing pinned users keep working while new users skip it.
- Anyone can run their own registry by implementing the OCI-compatible API; large orgs run private mirrors.
- Marketing-friendly. "Carbon-native has a plugin registry" sounds like a real ecosystem.

**What it costs:**
- We operate registry infrastructure from day one. Hosting, uptime, abuse handling, CDN, search index, ToS, account management, payment if anyone charges (we wouldn't), takedown response. This is *real* operational commitment.
- The bandwidth bill grows with the user base. Cargo's bandwidth costs are genuinely large; we don't have that budget.
- The "default registry" question is fraught. Is it `registry.carbon.dev`? Who runs it? What's the policy on namespace squatting? Premature questions for a pre-v1 framework.
- The whole shape commits us to the JavaScript-ecosystem dynamic of "registry compromises produce ecosystem-wide events." This is a known cost (npm has had several); we'd be inheriting it.
- Building the registry is a multi-month project on its own.
- If the registry goes down for an hour, *every* app's CI fails on `carbon plugin sync`. Mitigation (mirrors, caching) is real engineering.

**What comparable projects do:**
- **npm**: full SaaS registry; the model. All the costs, all the benefits.
- **crates.io**: same shape; Cargo-specific. Operated by Rust Foundation; the bandwidth bill is real and was a serious concern in their early years.
- **Docker Hub / GHCR / ECR**: OCI registries. The OCI shape is genuinely portable; "any cloud's container registry can serve Carbon plugins" is achievable.
- **PyPI**, **RubyGems**, **Maven Central**: same shape, language-specific.

There's a precedent class for "language ecosystems with central registries" and it's overwhelmingly successful. The cost is operating the registry; the benefit is the network effect.

**Effort to ship from current state:** very large. About 4–6 months for a credible MVP, plus ongoing operational cost.

## What v1 is actually about

v1 is the pre-marketplace phase. The plugin ecosystem at v1 is small — the four reference plugins, plus whatever early-adopter plugins the lighthouse users build. There's no "long tail of obscure plugins" yet. Discovery is mostly word of mouth or "Carbon's docs link to a curated list of recommended plugins."

In that regime, option A's lack of discovery is a feature, not a bug. If you're early enough that there are 12 plugins worth caring about, a static curated list is a better experience than a search box. The cost of building and operating a registry is misallocated: you're paying for a marketplace before there's a market.

The triage's recommendation is essentially "ship A at v1, ship A+static-index at v1.5, defer C indefinitely." That's a sequencing argument, not a final-shape argument. The static-index layer (a JSON file behind a CDN, listing plugin name → versions → URLs) does most of what option C buys for less than 1% of the operational cost. We can keep it static for years.

The case for jumping straight to C is: "we want to look serious about the ecosystem from day one, and registries are the legible signal of seriousness." That's not nothing — early plugin authors might not bother to write plugins for a framework that doesn't have a registry yet. But it's a marketing argument, not an engineering one.

The case against B is: per-platform packages solve a download-size problem we don't have at this scale (median plugin is < 1 MB) at the cost of substantial publishing complexity. If the median plugin grows to 10+ MB later, B becomes more attractive — but that's a v3 decision, not v1.

## Comparison table

| Dimension | A: signed tar + URL/git | B: npm-style per-platform | C: bespoke SaaS registry |
|---|---|---|---|
| v1 effort | ~6 weeks | ~10 weeks | ~4–6 months |
| Operational footprint | none (until v1.5 static index) | medium (registry or npm dep) | continuous (uptime, abuse, search) |
| Author publish flow | one tar to anywhere | five packages to npm/registry | publish via CLI to registry |
| User install flow | URL or git pin | name + semver | name + semver |
| Multi-platform handling | one bundle, picks at install | per-platform packages | per-platform within a version |
| Reproducibility | strict (URL + sha256) | strict (per-platform sha) | strict (registry serves immutable URLs) |
| Discovery | none → static index v1.5 | npm search | built-in |
| Yank semantics | n/a (republish elsewhere) | npm-shaped | first-class |
| Trust roots | publisher key in `carbon.toml` or system store | npm or registry | publisher accounts on registry |
| Bandwidth bill | author's hosting | npm/registry's | ours |
| Risk profile | very low | medium (publisher complexity) | high (operational) |
| Match to scale of v1 ecosystem | right-sized | over-engineered for download-size | over-engineered for scale |

## What the lockfile looks like under each option

The lockfile is the key reproducibility artifact regardless of which option we pick. Worth showing the difference.

**Option A**:
```toml
[plugins.carbon-clipboard]
version = "1.2.4"
source = "url"
url = "https://carbon.example.com/plugins/carbon-clipboard-1.2.4.tar"
sha256 = "8b9d3e..."
abi = "1"
signature = "RWQf6LR..."
publisher = "carbon-org"
permissions = [...]
```

**Option B**:
```toml
[plugins.carbon-clipboard]
version = "1.2.4"
source = "registry+https://registry.carbon.dev/"
abi = "1"
signature = "RWQf6LR..."
publisher = "carbon-org"
permissions = [...]
[plugins.carbon-clipboard.platforms.linux-x86_64]
sha256 = "..."
[plugins.carbon-clipboard.platforms.darwin-aarch64]
sha256 = "..."
# ... etc per platform
```

**Option C**:
```toml
[plugins.carbon-clipboard]
version = "1.2.4"
source = "registry+https://registry.carbon.dev/"
sha256 = "..."  # of the registry-served bundle
abi = "1"
signature = "RWQf6LR..."
publisher = "carbon-org"
permissions = [...]
```

Option A's lockfile is the simplest and the most self-contained. Option B's records per-platform hashes; Option C's records one hash but trusts the registry to serve it.

## What you're actually picking between

The real question is **how much marketplace are you willing to pre-build, and at what cost?**

If "ship the simplest thing that works, defer marketplace shape until we have a marketplace": option A, with a v1.5 static-file index when the ecosystem grows past ~30 plugins.

If "we want a credible registry from day one, willing to pay the operational cost": option C, with a multi-month build-out and indefinite hosting.

If "we want per-platform downloads even at v1 because plugins will be large": option B. This is mostly only the right answer if you expect early plugins to be 10+ MB each, which they won't be (the four reference plugins are all < 1 MB).

## My recommendation if you want one

You said don't choose for you, so I won't. But I'll flag where I'd lean: **option A at v1.0, with a static-file registry index landing at v1.5 when the ecosystem is large enough to need discovery.** Plus a clear "we'll re-evaluate option C at v3+" note for honesty.

The reasoning: option A is right-sized for v1's ecosystem scale, costs nothing to operate, and the migration to option C later is straightforward (the registry just resolves names to URLs that point at the same signed-tar shape). Option C is the right end state in some hypothetical future where Carbon has a real marketplace, but building it pre-marketplace pays for infrastructure we don't have a market for yet.

Option B is hard to justify on the merits. Per-platform packages solve a problem (multi-MB plugin downloads) we don't have, at a cost (publishing complexity) we'd rather not pay. If plugins grow to that size later, we can revisit.

But the call is yours. Tell me which, and I'll wire it across `signing-and-trust.md` (publisher key shape), the CLI's `plugin add/sync/publish` verbs, the lockfile format, and `marketplace-shape.md` (which depends on this choice).

## Open sub-questions

Whatever you pick, these need answers downstream:

1. **What's the canonical URL convention for plugin tars?** GitHub Releases is the obvious default; we should document the recommended layout (`https://github.com/<author>/<plugin>/releases/download/v<version>/<plugin>-<version>.tar`) and the publish CLI should default to it.
2. **What's the signature file format?** A separate `.sig` next to the `.tar`? An attached signature embedded in the tar's metadata? Detached `.sig` is simpler and matches `minisign`-shaped tooling.
3. **How does `carbon plugin add <url>` handle redirects?** Curl-style follow-redirects with a max count? Refuse on cross-origin redirects? A redirect chain ending at a different domain than the original is a real attack surface.
4. **What about source-only distribution?** Some plugin authors will publish source and expect users to build. Do we ship a "build from source" code path in v1, or require pre-built binaries? Per `carbon-ideas/production/runtime-v1/04-plugin-distribution.md§carbon plugin add`, the v1 design supports source-only ("If source-only, run cargo build"). That's substantial extra surface; consider deferring to v1.x.
5. **How does the install verify the platform binary works?** `dlopen` and immediately call `carbon_plugin_entry`; if it returns an error or crashes, refuse the install. Doesn't catch every problem but catches obvious incompatibility.

These can wait until you've picked a shape.

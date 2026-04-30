# Plugin marketplace — distribution, versioning, `carbon add`

Status: **design doc**, not yet implemented. This sketches the v1 we should
build behind `carbon add <plugin>`, what we defer to v2+, and the open
questions we need to answer before shipping.

Scope: native plugins (Layer 2 — `.dll` / `.so` / `.dylib`). Pure-JS Layer 3
helpers ride normal `bun install` / `npm install`; build-time Layer 4
plugins do too. The marketplace problem is unique to Layer 2 because the
artifact is a **per-platform binary** that has to match the runtime's ABI.

---

## 1. Naming + namespace

**Recommendation (v1).** Plugin packages start with `carbon-` and are
published to npm under that name:

| Plugin | npm package | Manifest name |
|---|---|---|
| Audio | `carbon-audio` | `carbon-audio` |
| Image | `carbon-image` | `carbon-image` |
| Canvas | `carbon-canvas` | `carbon-canvas` |
| Clipboard | `carbon-clipboard` | `carbon-clipboard` |
| HTTP | `carbon-http` | `carbon-http` |
| SQLite | `carbon-sql` | `carbon-sql` |

The package name and the plugin's manifest name **must agree** — the
`[plugins.<name>]` block in `carbon.toml` keys off the manifest name, and
`carbon add carbon-audio` should be equivalent to `carbon add audio` (we
strip the `carbon-` prefix when looking up).

### Per-platform artifacts

A single npm package contains the plugin's TS types, JS shim (for
`carbon:audio` re-exports), `carbon-plugin.toml`, and a per-platform binary
under `prebuilds/`:

```
carbon-audio/
├── package.json                 (declares "carbon" field, see below)
├── carbon-plugin.toml           (manifest copy for the build-time validator)
├── src/index.d.ts               (TS types for `import { AudioContext } from "carbon:audio"`)
├── src/index.js                 (re-exports `globalThis.AudioContext`, etc.)
└── prebuilds/
    ├── windows-x64/carbon_audio.dll
    ├── windows-arm64/carbon_audio.dll
    ├── macos-x64/libcarbon_audio.dylib
    ├── macos-arm64/libcarbon_audio.dylib
    ├── linux-x64/libcarbon_audio.so
    └── linux-arm64/libcarbon_audio.so
```

The `package.json` declares a `carbon` field with metadata `carbon add` reads
without unpacking the whole tarball:

```json
{
  "name": "carbon-audio",
  "version": "0.4.2",
  "carbon": {
    "abiVersionMajor": 1,
    "abiVersionMinor": 0,
    "minRuntimeVersion": "0.3.0",
    "capabilities": {
      "required": ["audio.output"],
      "optional": ["audio.input"]
    },
    "modules": ["carbon:audio"],
    "platforms": ["windows-x64", "macos-x64", "macos-arm64", "linux-x64"]
  }
}
```

Platform tuples follow Node's `process.platform`-`process.arch` convention
(no triple, no `pc`). The runtime's host platform string is computed once at
startup; `carbon add` matches against that.

---

## 2. Versioning

Every plugin is independently versioned (semver). Plus an **ABI-version
declaration** that gates compatibility with the runtime:

```toml
# carbon-plugin.toml inside the plugin package
name = "carbon-audio"
version = "0.4.2"
abi_version_major = 1     # MUST match runtime's CARBON_PLUGIN_ABI_VERSION_MAJOR
abi_version_minor = 0     # plugin can be older than runtime; not newer
```

Rules (see `ARCHITECTURE_RULES.md` for the canonical statement):

1. carbon-mini **refuses to load** a plugin whose `abi_version_major` doesn't
   match its own. The error is loud; the user is pointed at `carbon add` to
   pull a matching version.
2. carbon-mini **accepts** a plugin whose `abi_version_minor` is ≤ its own.
   The plugin won't see hooks added in newer minor versions (it didn't
   register them); the runtime simply doesn't dispatch them.
3. A plugin with `abi_version_minor` *greater* than the runtime's is
   rejected (the plugin might call host helpers the runtime doesn't have).
4. `minRuntimeVersion` in `package.json carbon` is a **soft** check — the
   resolver prefers a plugin whose version matches the runtime, but a user
   can override with `carbon add audio --force`.

### Compatibility matrix

| carbon-mini version | Plugin ABI it loads |
|---|---|
| 0.x | abi_major 1, abi_minor ≤ 0 |
| 1.x | abi_major 1, any minor |
| 2.x | abi_major 2 (forces every plugin to recompile) |

We commit to **no MAJOR ABI bump within a calendar year** once we hit 1.0.
Pre-1.0 we may bump major as the contract solidifies, but we ship migration
notes each time.

---

## 3. The `carbon add <plugin>` workflow

```
$ carbon add audio                # latest version compatible with current runtime
$ carbon add audio@0.4            # specific version (or version range)
$ carbon add audio@0.4.2          # exact version
$ carbon add ./plugins/my-thing   # local path (for development)
$ carbon add github:user/repo     # git URL (for prereleases)
```

### Behaviour

1. **Resolve.** Look up `carbon-audio` on npm (or in the plugin registry, if
   a custom one is configured). Pick the highest version whose `carbon.abiVersionMajor`
   matches the runtime's, `abiVersionMinor` ≤ the runtime's, and `platforms`
   includes the host. If `--force` is set, skip the ABI check and warn.
2. **Capability prompt.** Show the plugin's `capabilities.required`:
   ```
   carbon-audio 0.4.2 requires the following capabilities:
     - audio.output     play audio to the system mixer
     - audio.input      (optional) capture from the microphone

   Continue? [y/N]
   ```
   Skip the prompt with `--yes`.
3. **Verify.** Check the SHA256 of the downloaded tarball against npm's
   integrity field. If a `.sigstore` bundle exists for the package, verify it
   (see "Trust + signing" below).
4. **Extract.** Pull the matching `prebuilds/<platform>/<lib>.<ext>` into the
   project's `plugins/` folder (or wherever the loader looks — the same path
   the runtime auto-resolves; see `PLUGIN_LOADER.md` for resolution rules).
5. **Update `carbon.toml`.** Add or update:
   ```toml
   [plugins.audio]
   version = "0.4.2"
   capabilities = ["audio.output"]
   ```
   The user can hand-edit afterwards — `carbon add` only writes; it never
   removes existing entries.
6. **Verify the manifest.** Open the placed `.dll`, call
   `carbon_plugin_manifest()`, parse the JSON, confirm name/version match what
   `carbon add` expected. If not, abort and roll back the file copy.

### Removal

```
$ carbon remove audio
```

Deletes `plugins/<name>.<ext>` and the `[plugins.<name>]` block. Doesn't
touch the npm package (that's `bun remove`'s job, if anyone is using the
TS-side `carbon:audio` shim).

### Updating

```
$ carbon update            # bumps every plugin to its latest compatible version
$ carbon update audio      # bumps just one
$ carbon outdated          # shows what would change
```

---

## 4. Trust + signing

Native binaries downloaded from a registry need a trust story. We don't have
one yet; here's the recommended path.

**v1 (ship now): rely on npm + GitHub-attested SHA256.**

- Plugin author publishes via npm (`bun publish` / `npm publish`). npm
  records the tarball's SHA512 in its integrity field; `carbon add` verifies
  the download matches.
- If the plugin's GitHub Actions workflow uses `actions/attest-build-provenance`,
  npm records the attestation. `carbon add` displays:
  ```
  carbon-audio 0.4.2  built from github.com/carbon-native/carbon-audio@a1b2c3d
                      on 2026-04-26 by GitHub Actions   (verified)
  ```
- Curated-list plugins (see Discovery below) are **required** to use
  attested workflows. Non-curated plugins display a warning instead.

**v2 (when adoption justifies): sigstore signatures.**

- Plugin authors sign releases with sigstore (keyless, OIDC-based). npm now
  supports sigstore bundles; `carbon add` verifies the bundle matches the
  release's GitHub commit.
- This closes the gap between "npm says this tarball has hash X" and "the
  actual maintainer is the one who pushed it" — npm itself can be a target.

**v3 (research): reproducible builds.**

- Plugin's repo includes a `Dockerfile.build` that produces a deterministic
  binary given the source tag. Independent verifiers can reproduce the
  artifact and compare hashes. Lots of moving parts (Rust compiler version,
  linker flags, libc version) — research-grade.

**Out of scope for any near-term version.** OS-level code signing (Authenticode,
codesign), which the user pays for and which we'd need to integrate per
plugin. Plugins themselves can sign their DLLs voluntarily; carbon-mini
doesn't enforce it.

### Gaps to close

- npm doesn't sign tarballs by default. Authors have to opt in to sigstore.
  We need to document the opt-in clearly, and require it for curated-list
  inclusion.
- Attestation only covers "this hash was built by GHA at this commit." It
  doesn't say the **source** at that commit is benign. That's a code-review
  problem, not a signing problem.
- A determined attacker who compromises the maintainer's npm token can
  publish a malicious version with valid attestation. Sigstore bundles +
  branch protection + 2FA on the npm account are the layered defense.

---

## 5. Discovery

**v1 recommendation: a curated list in this repo.**

`docs/PLUGIN_LIST.md` (to be created) — a hand-maintained registry of
plugins we vouch for. Inclusion criteria:

1. Source is public (GitHub or equivalent).
2. Builds are reproducible (or at minimum, attested via sigstore /
   GitHub-attest).
3. Manifest declares capabilities accurately (we audit on inclusion;
   subsequent versions are trusted).
4. The plugin has at least one example app demonstrating usage.
5. License is MIT, Apache 2.0, MPL 2.0, or BSD-N-clause. (Copyleft licenses
   that would force the host app to relicense are excluded — plugins ship
   inside user apps.)
6. The maintainer is reachable and responsive to security reports.

`carbon add audio` first looks up the curated list. Falls back to the npm
registry with a warning when the package isn't curated.

**v2: a registry website.**

A simple static site (`registry.carbon-native.dev`, paralleling crates.io)
that aggregates curated + attested community plugins, shows download counts,
links to the source, and lists alternate plugins for the same capability.
The registry is read-only — publishing still happens through npm. The
website is just a discovery layer.

**v3+: federated registries.**

Users can configure additional registries in `~/.carbon/config.toml`. Useful
for private-sector plugin distribution (a company publishing internal
plugins to its own registry without putting them on npm).

---

## 6. Local plugin development

Already wired up via the `carbon plugin` CLI (Agent A). The flow:

```
$ carbon plugin new my-thing --lang rust
$ cd my-thing
$ carbon plugin build --release      # produces target/release/<name>.<ext>
$ carbon plugin install              # symlinks/copies it into the user's app
```

`carbon plugin install` is roughly equivalent to `carbon add ./.` from inside
the plugin directory. It writes a `[plugins.<name>] path = "../my-thing/target/release/..."`
entry to the **host app's** `carbon.toml`, not the plugin's. The host app is
identified by the nearest `carbon.toml` walking up from CWD (with
`--app=<path>` to override).

### Hot-reload of a local plugin in dev

**Open question.** Right now, a plugin DLL is loaded once at runtime startup
and stays loaded until shutdown. Reloading a recompiled DLL would require:

1. The runtime watching the DLL's mtime (cheap — same poller as the bundle).
2. Calling `dispatch_on_shutdown()` for that specific plugin.
3. `Library::drop` (libloading) to unload.
4. Re-`dlopen`, validate manifest, dispatch `register` + `after_reload`.
5. Plugins would need to surface "what state to checkpoint" via a new hook,
   because their JS-side handles (`globalThis.AudioContext`, etc.) get
   re-installed but any in-flight async work has to be cancelled.

That's a meaningful new hook surface and a real risk of subtle leaks if
plugins don't tear down cleanly. **Defer to v2.** For v1 dev workflow, restart
the runtime when the plugin changes — `carbon plugin build --watch` rebuilds
the DLL, and the user's `carbon dev` watcher already sees the bundle change
indirectly (plugins typically re-export to JS via the build pipeline). For
DLL-only changes, ctrl-C and re-run.

---

## 7. Capability transparency

The plugin loader already enforces capabilities at load-time (see
`PLUGIN_LOADER.md`). The marketplace layer adds **prompt-on-grant**:

```
$ carbon add http
carbon-http 0.2.1 requires the following capabilities:
  - network    open outbound TCP/UDP sockets and HTTPS connections
Continue? [y/N] y

Wrote plugins/carbon_http.dll (412 KB)
Updated carbon.toml:
  [plugins.http]
  version = "0.2.1"
  capabilities = ["network"]
```

A plugin can never **escalate** beyond what the user has granted. If the
plugin's manifest declares a new required capability in a later version,
`carbon update` re-prompts:

```
$ carbon update http
carbon-http 0.3.0 requires NEW capabilities not in your carbon.toml:
  - clipboard.write    plugin now copies the response Body to the clipboard

Continue? [y/N]
```

Optional capabilities aren't prompted; the plugin gates features on them at
runtime and the user can hand-grant them in `carbon.toml`.

### Inspecting an installed plugin

```
$ carbon plugin info audio
Name:          carbon-audio
Version:       0.4.2
ABI:           v1.0
Source:        npm:carbon-audio@0.4.2  (sigstore: github.com/carbon-native/carbon-audio@a1b2c3d)
Capabilities:  required: audio.output     granted: audio.output
               optional: audio.input      granted: (none)
Modules:       carbon:audio
Path:          plugins/carbon_audio.dll
SHA256:        e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
```

---

## 8. Future work (not in v1)

- **Plugin sandbox.** Native code can do anything the host process can.
  Capability declarations are a *trust* model, not an *enforcement* model.
  Genuine sandboxing would require either (a) an OS-level mechanism
  (Windows AppContainer, Linux seccomp, macOS sandbox-exec — all heavy
  lifts), or (b) a plugin-side WASM target so plugins run in a wasmtime
  sandbox at the cost of FFI speed and Rust crate compatibility. Neither is
  free; flag for v3+.
- **WASM plugins.** A `.wasm` plugin packaged into the same npm format as a
  `.dll`. Same `carbon add` workflow, different loader. Trades performance
  (3–10× slower than native) for cross-platform portability (one binary,
  any OS) and sandboxing (wasmtime). Worth prototyping when a real use case
  shows up.
- **Plugin update notifications.** `carbon dev` checks the registry once per
  day for compatible-major-version updates and prints a one-liner at
  startup. Off by default; opt in with `[carbon.cli] check_updates = true`
  in the user's `~/.carbon/config.toml`.
- **Multi-runtime version coexistence.** A single project pinned to a
  specific `carbon-mini` version — the plugin resolver picks artifacts
  matching that version specifically. Already partly enabled by
  `minRuntimeVersion`; needs CLI ergonomics.
- **Private registries.** See Discovery section, v3.
- **Plugin telemetry opt-in.** Optional plugin self-reports (load time,
  error rate) flowing to the maintainer. Privacy-fraught; deferred.

---

## Open questions for v1 review

1. **npm or our own registry?** v1 leans on npm so we don't have to run
   anything. Risk: npm's package-name squatting, dependency-confusion
   attacks. Mitigation: curated list + sigstore. Acceptable for v1.
2. **Where does the DLL get cached?** Per-project `plugins/` is simple but
   duplicates artifacts across projects. A per-user cache
   (`~/.carbon/cache/plugins/`) with hardlinks would save space. v1 ships
   per-project; v2 adds the cache.
3. **What happens on `bun install`?** Today, `carbon-audio` from npm
   includes prebuilds. `bun install` extracts them to `node_modules/...`.
   Should `carbon add` instead `bun install` and **link** from `node_modules`
   into `plugins/`, so npm + carbon stay in sync? Recommended yes — saves
   double-download and surfaces conflicts cleanly.
4. **How do we handle the ".dll on Windows requires the user's app to ship
   it" question?** Same as today: the loader looks in `<project>/plugins/`,
   `carbon build` packages everything in that folder into the final
   distributable. Documented in the build pipeline section of `OVERVIEW.md`.

---

## See also

- `ARCHITECTURE_RULES.md` — why plugins exist (Layer 2 contract)
- `PLUGIN_LOADER.md` — how the runtime resolves and loads plugin DLLs
- `PLUGIN_AUTHOR_GUIDE.md` — how to write a plugin
- `BUILD_PLUGINS.md` — Layer 4 plugins, the `carbon:*` import resolution
- `packages/carbon-sdk/README.md` — full ABI + SDK reference

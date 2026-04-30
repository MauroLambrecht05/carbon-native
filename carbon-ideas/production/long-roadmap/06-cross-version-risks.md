# Cross-Version Risks

The per-version dossiers each carry a local risk register. This file collects risks that
*span* versions — failures that compound across releases and that no single version's
risk list can fully own.

## 1. ABI stability across plugin tiers

**Span.** v1 (Rust+Zig SDK) → v2 (WASM tier) → v3 (distributed plugins).

**Failure mode.** Every new plugin tier tempts a rewrite of the IPC ABI. Each rewrite
breaks all existing plugins. Three tiers means three opportunities to fragment.

**Mitigation.**
- Wire format frozen in v1.0 with a published spec; ADR required for any change.
- WIT (Component Model) interfaces are the *common dialect*; Rust/Zig/WASM speak it.
- v3's distributed transport extends the v1 framing; it does not replace it.
- Compatibility tests in CI: every supported tier runs a fixed plugin against every
  supported runtime.

**Trip-wire.** A v2.x or v3.x change that requires a major-version bump on plugins is a
red-flag review.

## 2. Ecosystem fragmentation

**Span.** v1 (single stdlib) → v2.5 (stdlib v2 redesign) → v3 (per-platform variants) →
v4 (token-driven stdlib v3).

**Failure mode.** Three stdlib redesigns in four majors leaves the ecosystem split into
non-interoperable component libraries built on different generations.

**Mitigation.**
- Each stdlib generation ships with a codemod from the previous.
- Compat packages for the prior generation supported through the next major.
- Stdlib redesigns happen at minor boundaries with at least a two-minor deprecation
  lead.
- A "stdlib drift report" tracks how much of the ecosystem has migrated; new generation
  is not started until prior is ≥80% adopted.

**Trip-wire.** Two stdlib generations live simultaneously for >18 months.

## 3. Mobile divergence

**Span.** v2.5 (iOS prototype) → v3.1 (iOS GA) → v3.2 (Android prototype) → v4 (mobile
as visual-editor consumption target).

**Failure mode.** iOS specifics leak into core; Android arrives and finds the abstractions
iOS-shaped; "universal Char" becomes desktop+iOS-only with Android as a permanent step-
child.

**Mitigation.**
- Universal-Char conformance suite runs on every target on every commit.
- Platform-specific code lives in *platform plugins*, not core.
- Android prototype runs against the conformance suite from day one, even when failing.
- v3.2's multi-engine coexistence is *the* shape; new platforms slot in, they don't
  reshape.

**Trip-wire.** A Char primitive grows a per-target branch.

## 4. AI dependence

**Span.** v4.1 (codegen) → v4.4 (replay-as-training-corpus).

**Failure mode.** Carbon's value story shifts from "great framework" to "great AI-pair
framework"; an LLM regression or pricing shift damages the product; enterprise rejects
cloud AI and Carbon's authoring story collapses.

**Mitigation.**
- Local LLM path is first-class, not afterthought.
- AI features are *additive* to the visual editor, never *load-bearing*.
- AST-patch validation gates every codegen output — quality is not a model property.
- Prompt packs are versioned plugins; replacing the model does not break the packs.

**Trip-wire.** A v4.x release ships a feature that *requires* an LLM at runtime to
function.

## 5. DSL drift

**Span.** v1 (Babel TSX) → v2.3 (macros, type-driven props) → v3.2 (target-conditional)
→ v4.0 (canonicalization for round-trip).

**Failure mode.** Each major adds DSL features; v4's visual editor cannot round-trip
the resulting surface; the LLM corpus is too large to reliably target.

**Mitigation.**
- DSL surface frozen at v1; additions go through ADR.
- v2.3 macros are *user-defined sugar*, not new core syntax.
- v3.2's target-conditional compilation is a single, well-scoped construct.
- v4.0's canonicalization is the contract: anything that doesn't round-trip is a bug.

**Trip-wire.** v3.x or v4.x adds a new TSX construct without a canonicalization rule.

## 6. Performance baseline drift

**Span.** v1.4 (baselines established) → v2.0 (beat baselines by 30%) → v3 (new
targets) → v4 (new instrumentation overhead).

**Failure mode.** Each new target/feature adds overhead; cumulative drift erases v2's
gains; v4's determinism instrumentation is the final straw.

**Mitigation.**
- Baselines tracked separately per target.
- Determinism is build-time opt-in; production defaults to native.
- Regression bot is non-negotiable; releases blocked on regression beyond threshold.
- A "performance debt" budget per major; if exceeded, no new features ship that major.

**Trip-wire.** Two consecutive minors regress on any tracked baseline.

## 7. Security model erosion

**Span.** v1 (capability manifest) → v2.1 (forwarding) → v3.3 (cross-machine projection)
→ v3.4 (enterprise SBOM/MDM).

**Failure mode.** Each addition makes the model more powerful and harder to reason
about; capability forwarding becomes the default; least-privilege devolves into "ask
for everything."

**Mitigation.**
- Default API is the simplest; forwarding requires explicit ceremony.
- Manifest review tooling surfaces "what does this app actually do" in plain language.
- Capability audit log default-on in dev; default-on for enterprise builds in v3.4.
- A "capability footprint" metric tracked across releases; growth requires justification.

**Trip-wire.** Median app capability count grows >2x release-over-release.

## 8. Devtools as a fork

**Span.** v1 (built-in) → v2.2 (time-travel) → v4.0 (devtools merged into visual editor).

**Failure mode.** Devtools and visual editor diverge; users learn two tools; some
features only in one.

**Mitigation.**
- v4.0 explicitly merges; devtools panels become editor panels.
- Editor extension API is the substrate; both share it.
- A single "Carbon Studio" name unifies the surface starting v4.0.

**Trip-wire.** A v4.x devtools-only feature exists with no editor counterpart.

## 9. Update mechanism trust

**Span.** v1.0 (full updater) → v1.2 (delta) → v3.4 (MDM-aware bundles) → v4.4
(replay-driven verification).

**Failure mode.** A bad update bricks an enterprise fleet; trust in `carbon publish`
collapses; slow rollouts become the norm.

**Mitigation.**
- Phased rollouts with automatic rollback by health metrics from v1.2.
- Signed update manifests, verified at install, from v1.0.
- Enterprise channel separation from v3.4.
- Replay-driven post-install verification from v4.4 (replay a canonical session, fail
  if it diverges).

**Trip-wire.** A delta-update incident in production with no automatic rollback.

## 10. Maintenance load on LTS

**Span.** v3.4 (LTS introduced) onward.

**Failure mode.** LTS commitments compound; v3 LTS, v4 LTS, v5 LTS all live; team
spends more time backporting than shipping.

**Mitigation.**
- Only one LTS branch active at a time (current LTS = previous major).
- LTS scope is *security only*; no feature backports.
- Sunset policy published at LTS start.
- Enterprise customers on LTS have a defined upgrade window; Carbon does not extend
  LTS in response to pressure.

**Trip-wire.** Two simultaneous active LTS branches.

---

## Summary heuristic

The single common thread across these risks: *every major version reuses the previous
major's substrate*. ABI, DSL, capabilities, IPC, scheduler, stdlib — each is a load-
bearing contract. The cheap version of risk management is to lock these contracts as
early as possible (v1.0 in most cases) and treat any change as an ADR-grade event.
The expensive version is to ship now and "fix it in the next major," which is how
projects accumulate Vue 2 / Vue 3 splits.

# CI guards

Performance work without CI guards is a leaky bucket. Wins land; over the next few months, unrelated changes erode them by tiny amounts each; nobody notices any individual regression because each is small; six months later, the cold-start time has crept back up by 30%. Without guards, performance is a pet project that has to be re-done every release. With guards, it's a discipline that compounds.

This file describes what we measure in CI, what thresholds gate PRs, what regression escalation looks like, and how Tracy archives feed the system.

## What gets measured per PR

A non-exhaustive list, in priority order:

1. **Kernel binary size.** Measured by `cargo bloat --release --crates` after the build. Both total size and per-crate breakdown captured.
2. **Cold-start to first frame.** Measured by spawning the kernel with a known minimal bundle and timing from `execve` to first paint. Repeated 5 times per CI run; median taken.
3. **Idle CPU.** Measured by running the kernel with a known idle bundle for 10 seconds, sampling CPU usage. Reported as average over the period.
4. **Idle memory (RSS).** Same scenario, sampled at the end. Reported as steady-state.
5. **First-paint with a representative bundle.** A "settings panel" or "dashboard" bundle exercised through layout + paint. Reports total time.
6. **FFI p99 latency.** A microbenchmark loop that calls a known plugin command 10,000 times; reports p99 wall-clock time.
7. **Reactive update p99.** A microbenchmark that updates a signal and measures time-to-effect-completion.
8. **Build-pipeline cold rebuild.** Time to build a known 200-file project from scratch.
9. **Build-pipeline warm rebuild.** Time to rebuild the same project after a single-file edit.

Each gets a baseline number per main-branch commit. A PR runs the same benchmarks; the delta is reported in the PR comment.

## The 10% threshold

A PR that regresses any tracked metric by more than 10% **fails CI** by default. The PR author has three options:

1. **Fix the regression.** Find what change caused it; address.
2. **Justify the regression.** Add an entry to `roadmap/16-performance-baselines/justified-regressions.md` (or equivalent) explaining why the regression is acceptable. A reviewer must approve the justification. Examples: "binary grew 2% because we added a new required feature" → acceptable with sign-off.
3. **Update the baseline.** If the regression is intentional and durable (e.g., we accepted slower cold-start in exchange for new functionality), update the per-metric baseline number explicitly. Requires sign-off.

The threshold being 10% rather than 1%: smaller thresholds cause too many false positives from CI runner variance. CI runners share hardware; cold-cache vs warm-cache effects produce 5–8% variance on cold-start measurements alone. 10% reliably catches real regressions while allowing for measurement noise.

For metrics with low variance (binary size, exact memory at known scenarios), the threshold can be tighter — 2% for binary size, 5% for steady-state memory. Per-metric thresholds are documented in `what-to-measure.md`.

## CI runner discipline

For benchmarks to be reliable, runners must be consistent. We use:

- **Dedicated CI runners** for performance benchmarks, separate from the runners used for unit tests and linting. Ideally on a single fixed hardware spec (a particular Linux machine with known CPU, fixed CPU governor, no other load).
- **A controlled scenario corpus.** The bundles benchmarked are versioned in the repo at `bench/scenarios/`. Each bundle has a fixed version; if you want to update a bundle, that's an explicit PR that updates the baseline.
- **Multiple runs per measurement.** Cold-start measured 5 times; we report median. Steady-state measured for 10 seconds. Worker contention in CI runners means a single sample is unreliable.
- **Locked toolchain version.** Rustc version, Bun version, Node version, etc. all pinned; bumping any is a deliberate PR that updates baselines.

Without this discipline, benchmark numbers are noise.

## Tracy archives in CI

Per `tracy-zones.md`, full Tracy capture sessions are archived per release. The CI flow:

1. PR builds the kernel with `--features tracy`.
2. Runs each benchmark scenario with Tracy capture enabled.
3. Captures are saved as `tracy-<scenario>-<commit-sha>.tracy` artifacts on the PR.
4. A reviewer can download and inspect a capture if a benchmark looks anomalous.
5. On main-branch merge, the captures are archived to a long-term artifact store, indexed by commit SHA.

This means: 6 months from now, when someone says "wait, when did cold-start regress?", we can pull the Tracy captures from each release and bisect.

## What `cargo bloat` integration looks like

Per release:

```yaml
- run: cargo bloat --release --crates -n 50 > artifacts/bloat-${{ github.sha }}.txt
- run: scripts/check-bloat-regression.sh artifacts/bloat-${{ github.sha }}.txt baseline/bloat-baseline.txt
```

The script compares per-crate sizes against the baseline. If any crate grew by more than 5% or any single crate grew by more than 100 KB absolute, it fails. The artifact is saved for inspection.

This catches the "we accidentally added a 2 MB crate" mistakes early. It does NOT catch "we accidentally added 50 KB across 30 crates" — those are caught by the kernel-binary-size guard above.

## What `cargo audit` and `cargo deny` integration looks like

Independently of perf benchmarks, security guards run on every PR:

- `cargo audit` flags any known-vulnerable crate version. PR fails on any high-severity issue. Lower-severity issues are warnings.
- `cargo deny` enforces our license policy and our blocklist (no specific crates by name). Configuration in `deny.toml`.

These are not perf guards but they share the same "fail PR on regression" pattern. Mentioned here for completeness; the security details are in `04-security-and-capabilities/supply-chain-checks.md`.

## What the PR-comment summary looks like

Every PR gets a comment from the perf bot:

```
🟢 Binary size: 1.62 MB (-30 KB / -1.8%)
🟢 Cold-start: 87 ms (median of 5; -3 ms / -3.3%)
🟢 Idle CPU: 0.3% (no change)
🟢 Idle memory: 71 MB (no change)
🟢 First-paint (settings bundle): 142 ms (-8 ms / -5.3%)
🟡 FFI p99: 480 µs (+15 µs / +3.2%)
🟢 Reactive p99: 12 ms (no change)
🟢 Build cold: 4.8 s (no change)
🟢 Build warm: 87 ms (no change)
🔴 cargo-bloat: rquickjs grew 8.3% — see attached diff
```

Green: improvement or no change. Yellow: minor regression (under threshold). Red: regression over threshold (PR blocked unless justified).

Reviewers use this to spot at a glance whether the PR is perf-neutral or has hidden costs.

## What happens on regression escalation

If a regression lands on main (typically because it was justified, or because the threshold was loosened), the regression is entered into a perf-debt log. Each entry has: which PR, what regression, what justification, what the plan is for paying it back if any.

Periodically (probably quarterly), the team reviews the perf-debt log and decides: are we paying these back, or are they becoming permanent baselines? Long-running unaddressed perf debt is a smell.

## What we don't do

- **Compare to absolute targets without context.** The 10% threshold is *relative to the previous baseline*, not relative to a fixed external goal. Absolute targets (cold-start under 100 ms, etc.) are aspirations documented elsewhere; they're not what gates PRs.
- **Run perf benchmarks on every commit.** They run on PRs and on main-branch merges. Feature-branch experiments don't pay the cost.
- **Block PRs on flaky benchmarks.** If a benchmark consistently has high variance, it's downgraded to "informational" rather than "gating" until the variance is fixed. False-positive blocking destroys trust in the system.
- **Run perf benchmarks for documentation-only PRs.** Save CI time. A label or path-filter excludes pure-docs PRs.

## What v1.0 success looks like

Every PR has the perf-bot comment. Every reviewer reads it. Regressions over 10% are rare and always either justified or fixed before merge. The Tracy archive has 6+ months of captures, accessible by commit SHA. Unjustified regressions never reach release builds.

The metrics on main-branch graphed over time should show: stable or improving. The first time someone wants to investigate "are we slowly getting slower?", the answer is in the graphs and is reassuring.

## What's deferred

- **Per-platform benchmarks.** v1.0 runs on a single Linux machine. Per-platform (macOS, Windows) benchmarks are nice but expensive (different runners). Defer to v1.1 or until a real cross-platform regression hits.
- **End-user-real-hardware sampling.** "What does cold-start look like on a 2018 Intel laptop with a slow SSD?" Real-world conditions differ from CI. This is what telemetry would solve, and we don't have telemetry. Defer indefinitely.
- **Distributed-tracing-style cross-process perf.** When subprocess plugins land (`03-plugin-system/sandboxing-tiers.md`), per-plugin perf becomes interesting. Defer until subprocess plugins are real.
- **AI-detected anomalies.** "Tracy capture for this PR looks weird in a way that's hard to articulate." Probably overkill for v1.0; periodic human review catches what matters.

## Open sub-questions

1. **Where does the baseline live?** Probably committed to the repo at `bench/baseline/`. Updated as part of the PR that updates it. Git history serves as the audit trail.
2. **How often does the baseline get refreshed?** On every main-branch merge that touches perf-affecting code? Periodically (quarterly)? Probably "on every merge that the perf-bot didn't flag," to capture small gradual improvements.
3. **What about the perf debt log location?** A markdown file in the repo? A GitHub project board? Probably a markdown file for simplicity; everyone can see it.
4. **Do we benchmark third-party plugins?** Probably not directly; plugins have their own perf gates. The first-party plugins that ship with carbon-native do get benchmarked.
5. **Build-pipeline benchmarks: included or separate?** The CLI's perf affects every developer; including it in the kernel-perf gate is reasonable. But the CLI benchmarks are different in shape (more about Bun + Babel than Rust). Maybe a separate perf gate in `01-cli/`.

These are tactical; the strategy (10% threshold + Tracy archive + per-PR reporting) is the load-bearing decision.

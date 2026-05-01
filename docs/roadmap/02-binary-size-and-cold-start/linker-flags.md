# Linker flags

Mostly free wins. The linker has knobs that produce a smaller, more secure, faster-to-load binary at zero or near-zero cost. Many of these aren't enabled today — not because we decided against them, but because nobody had time yet.

This file walks each one: what it does, what it costs, what it buys, whether to enable.

## `--icf=safe` (Identical Code Folding)

A Rust binary monomorphises generics — every distinct combination of type parameters produces a separate copy of the function. Many of these copies end up with identical machine code (because the type parameters didn't actually change the codegen). ICF detects identical code blocks and merges them, leaving one copy plus jumps.

`--icf=safe` is the conservative variant: only merge functions whose addresses can be proven not to be compared via `==`. The aggressive variant `--icf=all` merges anything identical regardless of address comparison, which breaks function-pointer equality (a real and surprising bug).

**Use `safe`. Always.**

For a typical Rust binary, `--icf=safe` saves 1–8% of binary size. For the carbon-mini kernel post-extraction (around 1.7 MB), that's 20–140 KB. Free.

Enable via:

```toml
# .cargo/config.toml
[build]
rustflags = ["-C", "link-arg=-Wl,--icf=safe"]
```

(Linux/mold/lld syntax. Slightly different invocation on macOS and Windows; equivalent flags.)

Caveat: the linker has to be `lld` or `mold` for this to work — GNU ld doesn't support `--icf`. Most modern Rust toolchains default to lld; we should confirm and document.

## `RELRO + BIND_NOW`

Read-Only-Relocations + immediate bind. After dynamic linking is done, the linker marks the GOT (Global Offset Table) read-only. Prevents a class of memory-corruption attacks that overwrite GOT entries to redirect function calls.

Free. ~1% binary size cost (some linker bookkeeping). Pure security win.

Linux/Unix only. Windows has its own equivalent (`/DYNAMICBASE` etc.).

Enable via:

```toml
[build]
rustflags = ["-C", "link-arg=-Wl,-z,relro,-z,now"]
```

## ASLR HE (high-entropy ASLR)

Address Space Layout Randomisation with high-entropy random base. Already on by default on most modern OSes for PIE binaries (which Rust release builds are by default).

Verify it's enabled by checking the binary's headers (`readelf -h carbon-mini.exe` on Linux, equivalent on others). If it's on, leave it; if it's not, the fix is making sure the binary is built as a Position-Independent Executable.

Free. Already mostly there.

## `--gc-sections`

Garbage-collect unused sections of the binary. Both rustc and lld do this by default for release builds, but it's worth verifying via `cargo bloat --release --crates`. If a section appears that shouldn't, it's a sign that something is preventing dead-code elimination.

Free. Should already be on.

## CFG (Control Flow Guard, Windows-only)

Compiler-inserted runtime checks that indirect calls (function pointers) only land at validated addresses. Defense-in-depth against control-flow hijacking attacks.

Cost: ~1% binary size, ~1–2% runtime overhead.

For a kernel that's mostly C-code-bridged via plugins, this is real defense. For a Rust-only program, the threat is small (Rust doesn't easily produce buggy indirect calls). Enable on Windows builds; it's the default for MSVC anyway.

Verify with `dumpbin /HEADERS carbon-mini.exe | findstr Guard`.

## CET / Intel CET (Windows 11+)

Hardware-enforced control-flow integrity (Indirect Branch Tracking + Shadow Stack). Available on Intel 11th-gen and later, AMD Zen 3 and later. The OS opt-in for it on Windows 11 is straightforward.

Free if the OS supports it. The binary just declares "I'm CET-compatible" via a flag and the OS enforces.

Enable on Windows builds via:

```rust
// build.rs
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-arg-bins=/CETCOMPAT");
    }
}
```

## `--strip-all` (vs the current `strip = "symbols"`)

Cargo's `strip = "symbols"` runs a Rust-aware strip that removes Rust symbols. The system linker can do `--strip-all` which removes more aggressively. The tradeoff: more aggressive stripping = smaller binary but harder to produce useful crash dumps.

Recommendation: stay with cargo's `strip = "symbols"` for now. It's the right balance. If post-extraction we still need more KB savings, revisit.

## `-fno-pie` is NOT what we want

On macOS, sometimes you'll see advice to disable Position-Independent Executable for size savings. **Do not.** PIE is required for ASLR; disabling it removes a major security feature for trivial size savings.

## Plugin-side considerations

These flags apply to the kernel binary, not plugins. For plugins:

- `--icf=safe` works the same way; enable in plugin templates.
- RELRO+BIND_NOW: enable.
- CFG/CET on Windows: enable.
- Position-Independent Code is mandatory for `.dll`/`.so`/`.dylib`; you can't disable it.

Plugin authors get all these by default if their template uses the framework's `.cargo/config.toml`. The framework provides this config; the plugin author doesn't have to know about it.

## What to enable, ranked

1. `--icf=safe` — biggest size win (~3–8% of post-extraction binary). Free. Enable.
2. RELRO+BIND_NOW on Linux/Unix — free security win. Enable.
3. `target-cpu = x86-64-v3` (and equivalents) — covered in `compiler-flags-choice.md` but lives at the linker too. Free perf win. Enable.
4. CFG on Windows — small cost, real security benefit. Enable.
5. CET on Windows 11+ — free hardware-enforced security. Enable.
6. ASLR HE — already on by default; verify.

This whole list takes about a day of work, mostly testing on each platform that the build still produces a working binary.

## Tooling: `cargo bloat`

`cargo bloat --release --crates` is the right verification tool. Run it before and after each linker-flag change. Confirms the binary actually got smaller in the way you expected. Catches regressions (a dependency upgrade that pulls in a giant transitive crate).

Run as a CI gate? Yes. `16-performance-baselines/ci-guards.md` has the details — fail any PR that grows the kernel binary by more than 5% without a justified reason.

## Open sub-questions

1. **Are all these flags the same on Windows / macOS / Linux?** Mostly no — each platform's linker has different flags. The `.cargo/config.toml` should have per-target sections. Implementation detail; do during the work.
2. **Should the plugin scaffolding `.cargo/config.toml` mirror the kernel's flags?** Yes — plugins should ship with the same security and size posture as the kernel. The scaffold template includes the right `.cargo/config.toml`.
3. **PGO and BOLT enabled at the linker level?** Both are post-link tools, not linker flags. Covered in `compiler-flags-choice.md` (deferred to v1.1+).
4. **Does `--icf=safe` interact with plugin hot reload?** No — plugin reload uses dlopen/LoadLibrary, which doesn't care about ICF. Function pointers within the kernel that ICF merged are stable across plugin reloads.

# 17 — Error Handling and Failure Modes

Errors are where most app shells reveal their character. Good error handling is invisible; bad error handling is the entirety of the user's experience when something goes wrong.

---

## D-160 — Error type strategy

**Decision.** thiserror, anyhow, or hand-rolled?

**Options.**
- **thiserror** for typed errors per crate; **anyhow** at edges only.
- **anyhow** everywhere (untyped).
- **Hand-rolled** typed enums.

**Deep dive.**

`thiserror` produces strongly-typed error enums with `#[derive(Error)]`; `From` conversions are explicit. `anyhow` provides `Box<dyn Error>` with downcasting. The right pattern combines them:

- Each crate defines its error type with `thiserror`.
- Public APIs return `Result<T, ThisCrateError>`.
- Application-level code uses `anyhow` to bubble up to the top.
- The boundary between layers explicitly converts (so error context is preserved).

The cost of hand-rolled enums is mostly typing (literally). Worth it for the clarity.

**Verdict.** **thiserror per crate, anyhow only at top-level/CLI edges.**

**Confidence.** High. **Rank.** ★★★★

---

## D-161 — Panic vs error policy

**Decision.** When to `panic!` vs return `Err`?

**Options.** Panic-only; error-only; mixed by category.

**Deep dive.**

The Rust convention: panics signal bugs; errors signal expected failure modes. IO errors, user input failures, network errors → `Err`. Index out of bounds, invariant violations, type-system holes → panic.

For Carbon, the rule is:
- Panics indicate Carbon-team bugs and abort the process (in release mode with `panic = "abort"`).
- Errors are the contract surface; users and integrations see them.
- Plugin panics are caught at the plugin boundary and converted to errors (the plugin is restarted; the host survives).

**Verdict.** **Errors for IO/users, panics for bugs; abort on panic in release.**

**Confidence.** High. **Rank.** ★★★

---

## D-162 — FFI error envelope

**Decision.** How does an error cross FFI?

**Options.** Stable error code + UTF-8 message; opaque pointer; serialized structured error.

**Deep dive.**

Across the C ABI, errors must be POD-able. The right shape: `(error_code: u32, message_ptr: *const u8, message_len: usize)`. The receiver dereferences the message; the caller owns the lifetime.

Across the JS bridge, a small structured object: `{ code: number, message: string, source?: object }`. The host emits it; JS consumes it.

Critically: never panic across an FFI boundary. The panic unwinds through C frames, which is undefined behavior. Wrap every FFI entry point in `catch_unwind`; convert panics to error codes.

**Verdict.** **`(code, msg_ptr, msg_len)` for C ABI; structured object for JS; `catch_unwind` mandatory at every entry.**

**Confidence.** High. **Rank.** ★★★

---

## D-163 — Recoverability classes

**Decision.** Should errors carry recoverability information?

**Options.** No classification; `Fatal/Restartable/Recoverable` enum; per-error tagging.

**Deep dive.**

Carbon's error UX must distinguish "show user a toast and continue" from "restart the affected window" from "kill the app." A category enum on every error makes this explicit.

The runtime uses the category to drive UX: Recoverable shows toast; Restartable triggers window/plugin restart with state preservation where possible; Fatal triggers a controlled shutdown with crash report.

**Verdict.** **Category enum on every error; runtime drives UX from it.**

**Confidence.** Medium. **Rank.** ★★

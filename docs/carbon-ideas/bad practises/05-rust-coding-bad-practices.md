# 05 — Rust Host Coding Anti-Patterns

The runtime is mostly Rust. These are the patterns that hurt in a long-lived, GUI-event-loop-shaped codebase — distinct from the patterns that hurt on a server.

---

## 1. `unwrap()` / `expect()` in handler paths

A panic in a request handler on a server kills one request. A panic on a desktop event loop kills the user's session.

**Bad:** liberal `unwrap`, `expect`, `panic!`, `unreachable!` in command bodies, event handlers, `setup` closures.

**Better:**
- `unwrap` is allowed only in `main()` startup and in test code. Linted everywhere else (`clippy::unwrap_used`, `clippy::expect_used`).
- Every `?` returns a typed error (`thiserror`, `snafu`, or hand-rolled).
- `setup` returns `Result`; wrap fallible startup in it.
- A panic in any task is caught (`std::panic::catch_unwind` / `tokio::task::JoinSet`), logged, and surfaced to the user as a typed error.

---

## 2. `Arc<Mutex<T>>` everywhere

Reach for `Arc<Mutex<HashMap<...>>>` for every shared state? You will deadlock. Especially when the lock is held across an `await`.

**Bad:**
```rust
let map = self.cache.lock().unwrap();
let v = expensive_async_op().await;  // lock held across await!
map.insert(k, v);
```
The `MutexGuard` is `!Send` — this won't compile with `tokio::sync::Mutex`, but `std::sync::Mutex` will compile and deadlock at runtime when another task tries to lock.

**Better:**
- Default to `parking_lot::Mutex` for short critical sections (no async).
- Use `tokio::sync::Mutex` only when you genuinely need to hold the lock across an `await` (rare — usually you should restructure).
- Use `RwLock` when reads dominate.
- Prefer message-passing (`tokio::sync::mpsc` to an actor) over shared mutable state for state larger than a flag.
- `dashmap` for concurrent-map workloads.

---

## 3. One global tokio runtime, sized like a server

The default `#[tokio::main]` spawns `num_cpus::get()` worker threads. On a 16-core dev machine, 16 workers steal each other's tasks, blow CPU caches, and make latency worse for the actual desktop workload.

**Bad:** `#[tokio::main]` in `main.rs`.

**Better:** explicit runtime construction (see `findings/01-runtime-optimization.md` §5.2): 2 workers, a separate `spawn_blocking` pool of 8, register with `tauri::async_runtime::set`. Profile and adjust per-app.

---

## 4. `block_on` in command handlers

`tauri::async_runtime::block_on(async { ... })` looks innocent and creates a deadlock when the current task is on the same runtime.

**Bad:** sync command that calls `block_on` to "use the async API."

**Better:** make the command `async`. Or use a sync command and run the async work via `tokio::task::spawn_blocking`. Never `block_on` from inside an async context.

---

## 5. Spawning per-request without shedding

`tokio::spawn` for every IPC call is fine until 100k commands/sec. The runtime queue grows without bound, memory blows up, eventually OOM.

**Bad:** `tokio::spawn` with no concurrency cap.

**Better:**
- Bounded queue per command (or per command class).
- `Semaphore` around heavy commands (e.g. file decompression, image decode).
- Drop or queue on overflow — explicit policy per command.

---

## 6. Allocator unaware of GUI patterns

`malloc/free` is fine on a server with predictable allocation. A GUI has bursty per-frame allocation: parse a JSON, build a layout, paint, free. The default allocator's per-thread arena fragments under this pattern.

**Bad:** ship the system allocator, ignore allocator behaviour.

**Better:**
- `mimalloc` is a drop-in replacement, ~80–150 KB extra binary, 1.2–2× faster on bursty workloads.
- Per-frame `bumpalo` for layout work; reset between frames.
- Don't use `wee_alloc` (slower, abandoned).

---

## 7. Cloning everything

Idiomatic Rust beginners copy `String` and `Vec<u8>` on every API boundary because the borrow checker complains otherwise.

**Bad:** every IPC payload is `String` (cloned), every config is `HashMap<String, String>` (cloned).

**Better:**
- `bytes::Bytes` for refcounted byte buffers.
- `Cow<'static, str>` for "usually a literal, sometimes a String."
- `Arc<str>` for app-wide constants.
- For very hot paths, lifetimes + borrows; for cold paths, clone is fine. Profile before optimizing.

---

## 8. `String` as a type system

`fn run(cmd: &str, args: &[&str], env: HashMap<String, String>)` — string typing for everything makes invalid states representable.

**Bad:** every domain concept is a `String` or `&str`.

**Better:** newtypes or enums:
- `WindowId(u32)`, `Capability(Cow<'static, str>)`, `IpcCommand(...)`, `Path(PathBuf)`.
- Enums for known sets: `Platform { Macos, Windows, Linux, ... }`.
- The compiler catches mismatches at the boundary.

---

## 9. `Box<dyn Trait>` for everything

Trait objects are great when you genuinely need dynamic dispatch. They are not great when you have three known impls and a 100 Hz hot path.

**Bad:** `Box<dyn Renderer>` in the per-frame loop. Every method call is an indirect jump, the inliner can't help.

**Better:**
- Generics (`fn paint<R: Renderer>`) when monomorphization is acceptable.
- Enum dispatch (`enum Renderer { Skia(SkiaRenderer), Vello(VelloRenderer) }`) when you have a small, closed set.
- Trait objects only for genuinely open-ended plugin surfaces.

---

## 10. Macro abuse

Tauri's `#[command]`, `#[cfg(...)]` matrix, and codegen-heavy plugins make build times slow and errors cryptic. The fix is not "more macros."

**Bad:**
- A macro that generates 200 lines of code from 5.
- Macros that hide async/await.
- Macros that pretend to be DSLs (e.g. embedding a config language in `macro_rules!`).

**Better:**
- Prefer functions, generics, derive macros.
- If you do write a proc macro, output minimal code that calls into normal functions. The macro should be a thin shell.
- `cargo expand` should produce something a human can read.

---

## 11. Forgetting `#[non_exhaustive]`

Every public enum without `#[non_exhaustive]` is a breaking change waiting to happen the next time you add a variant.

**Bad:** ship `pub enum Event { Click, Move, Resize }` in v1, add `Drag` in v1.1 — semver major break.

**Better:** `#[non_exhaustive]` on every public-facing enum and struct that might grow. Or model the closed cases explicitly (`enum WindowEvent { Closed, Resized, ... }` is intentionally closed; `enum AppError` should be non-exhaustive).

---

## 12. No `#[must_use]` on builders

`Builder` patterns where the user forgets `.build()` are common. Without `#[must_use]`, the compiler doesn't warn.

**Better:** `#[must_use = "the builder must be finalized with .build()"]` on every builder return type.

---

## 13. Ignoring drop ordering

Drop runs in reverse-declaration order. Resources that depend on each other (e.g. WebView before the OS event loop, GPU surface before the device) need explicit ordering.

**Bad:** struct fields in arbitrary order; on shutdown, the GPU device drops before the surface, segfault.

**Better:**
- Order fields explicitly with the dependency in mind.
- `ManuallyDrop` for resources that need a specific shutdown sequence.
- A `shutdown()` method that runs the sequence, with `Drop` as a fallback that logs if `shutdown()` wasn't called.

---

## 14. `tracing` set up wrong

A `tracing_subscriber::fmt()` that writes to stdout is fine in dev. In production you want structured logs, sampling, and a way to ship them.

**Bad:**
- `println!` everywhere instead of `tracing`.
- `tracing` initialized once per command (wastes everything).
- All-or-nothing log level.

**Better:**
- `tracing` everywhere, `instrument` on every command and event handler.
- Subscriber set up once in `main()`; level controlled by env var (`RUST_LOG`).
- For desktop, write to a rotating file in `paths.cache()`, not stdout (no terminal).
- Optional crash reporter (Sentry, BugSnag, or a self-hosted equivalent) wired to the same subscriber.

---

## 15. Forgetting cancellation

A user-initiated download taking 30s. The user closes the window. The download keeps running, holds a file handle, prevents app exit.

**Bad:** spawn long-lived tasks without a cancellation handle.

**Better:**
- Every spawned task takes a `CancellationToken` (from `tokio-util`) or its equivalent.
- Window close cancels all tasks scoped to that window.
- App exit cancels all tasks; wait for them with a timeout, log if any leak past it.

---

## 16. `unsafe` without justification

Most of `unsafe` in a runtime is in FFI and SIMD. Both are unavoidable. Both are also where bugs hide.

**Bad:**
- `unsafe` blocks without a `// SAFETY:` comment.
- `unsafe impl Send/Sync` to silence the compiler.
- `transmute` for "performance."

**Better:**
- `// SAFETY: ...` on every `unsafe` block, explaining the invariant.
- `cargo miri` in CI for the host-side code (won't run UI code but catches a lot of FFI mistakes).
- Wrap `unsafe` FFI in a thin safe wrapper, then never write `unsafe` outside that wrapper.

---

## 17. Eager static initialization

`once_cell::sync::Lazy` and `lazy_static!` are fine. `Lazy` that opens a file, fetches a config, or does network work at first access is a startup hazard waiting to surprise you.

**Bad:** `static CONFIG: Lazy<Config> = Lazy::new(|| Config::load_from_disk().unwrap());`

**Better:** explicit init in `main`, returning a `Result`. Pass the config as a struct, not a global.

---

## 18. Forgetting that Windows paths break everything

Backslashes, drive letters, UNC paths (`\\?\C:\...`), case-insensitive but case-preserving, MAX_PATH 260 unless long-path is enabled.

**Bad:**
- `path.to_str().unwrap().split('/').collect()` — fails on `\`.
- Hard-code `/` as separator.
- Use `Path::display()` for anything other than logging (it is lossy).

**Better:**
- `Path::components()` is the cross-platform way.
- `dunce` crate normalises `\\?\` away on Windows.
- Test paths with non-ASCII (`C:\Users\Lukáš\...`) and very long paths (>260 chars).

---

## 19. No feature-flag hygiene

The `tauri` crate has dozens of features. A new dependency adds five. By v0.8 you have 200 transitive features, 30 unused, and `cargo build` takes 8 minutes.

**Bad:** `default = ["everything"]` and never audit.

**Better:**
- `default-features = false` everywhere by default; opt in.
- Periodic `cargo tree -e features` audit.
- CI build matrix includes minimum-feature builds.

---

## 20. Build scripts (`build.rs`) doing too much

`build.rs` is run on every fresh build. Network calls, code generation, downloading toolchains — all things that should be in a separate `xtask` or `cargo-make` runner.

**Bad:** `build.rs` fetches a 50 MB protoc release on first build behind a corporate firewall. Cargo build "hangs."

**Better:**
- `build.rs` does cheap, deterministic, offline things only.
- Heavy work goes in `cargo xtask <verb>`, run explicitly.
- Generated code is committed when feasible (vendoring beats every-build regen).

---

## Summary

Rust is unforgiving in the small (lifetimes, locks) and unforgiving in the large (build matrix, allocator, drop order). Most of the wins are about being deliberate up front: typed errors, sized runtimes, capped concurrency, audited features, no `unwrap` in the hot path.

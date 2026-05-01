# 99 — Micro-Wins List

Concrete, actionable performance items. One per line. Group by area.
Most are 1-line code changes or build-flag tweaks; some require a few
days. No item should take more than a week without explicit deeper
investigation.

## Compiler flags and build settings (20)

1. `RUSTFLAGS="-C target-cpu=x86-64-v3"` for the host build; covers ~95% of installed x86 hardware with AVX2/BMI2/FMA.
2. For Apple Silicon: `target-cpu=apple-m1` is the safe baseline; `apple-m3` if you ship Apple-Silicon-only.
3. For ARM Linux desktop: `target-cpu=neoverse-n1` baseline; `target-feature=+sve` if servers.
4. Set `lto = "thin"` in release; 5–15% perf, 5–15% size, ~30% link time.
5. Set `codegen-units = 1` in release; +5% perf, +50% link time. Worth it.
6. `panic = "abort"` in release; smaller binary, no unwinding tables, faster panic path.
7. `strip = "symbols"` in release; ~30% size reduction.
8. Set `opt-level = 1` for `dev.package."*"`; 15–25% faster incremental builds.
9. Set `debug = "line-tables-only"` in dev; saves multi-second builds without losing useful backtraces.
10. Set `incremental = true` in dev (default), `false` in release (default); never the other way.
11. Set `split-debuginfo = "unpacked"` on macOS dev profile; saves 2–5 s rebuilds.
12. Use `-C link-arg=-Wl,--icf=safe` (lld/mold) for identical-code-folding; ~2–5% binary size.
13. Use `-C link-arg=-Wl,-z,relro,-z,now` for full RELRO + bind-now; tiny startup cost, security win.
14. Cranelift codegen for dev (`codegen-backend = "cranelift"` on nightly); 2–3× faster codegen.
15. Avoid `#[inline(always)]` blanket; reserve for measured hot paths. The optimiser is usually right.
16. Use `#[inline]` (without `always`) on small public functions to enable cross-crate inlining.
17. Use `#[cold]` on error-path branches to nudge the optimiser toward keeping them out of hot icache.
18. Use `likely` / `unlikely` (`std::intrinsics`, nightly) on critical branches when measurement supports it.
19. PGO with `cargo pgo`: 5–15% perf, requires representative workload. Worth it for the host engine.
20. BOLT post-link optimisation: another 5–10% on top of PGO. CI integration is non-trivial.

## Linker and layout (10)

21. Switch to `mold` on Linux; 4–25× link time. Single biggest dev-loop win.
22. Switch to `lld-link` on Windows MSVC target; 5–10× link time.
23. macOS 14+: `ld-prime` is the default and is 2× faster than ld64.
24. Use `-Wl,--gc-sections` (default with cargo) to drop unreferenced sections.
25. Pre-link symbol versioning in shared deps to keep the symbol table small.
26. Use `dlopen(RTLD_LAZY)` for plugins so unused symbols aren't resolved at load.
27. Order frequently-called functions adjacent in the binary (PGO/BOLT do this automatically).
28. Use `__attribute__((hot))` (clang) on Skia/Vello shim functions if you compile any C++ in-tree.
29. Use `__builtin_expect` in any FFI'd C/Rust code for predictable branch directions.
30. Build-id-based debug info splitting: ship stripped binary, archive `.debug` for symbolication.

## Memory and allocator tuning (20)

31. `#[global_allocator] mimalloc::MiMalloc` — 10–15% throughput, ~10% RSS reduction. One line.
32. Set `MIMALLOC_LARGE_OS_PAGES=1` on Linux for 2 MiB transparent huge pages on large allocs.
33. Disable `MIMALLOC_PURGE_DELAY` (`= -1`) for low-latency idle paths; ages pages slower.
34. On Linux, set `MADV_POPULATE_READ` on mmap'd assets to prefault pages; eliminates first-access faults.
35. Use `MADV_DONTNEED` on regions you've finished with; returns physical pages to the OS.
36. Pre-touch the heap at startup: `Vec::with_capacity(4 * 1024 * 1024)` then drop; reduces page-fault jitter on first frame.
37. Pad hot atomics to 64 B (`crossbeam_utils::CachePadded`) to avoid false sharing with cold neighbours.
38. Use arena allocation (`bumpalo`, `typed-arena`) for per-frame scratch; one allocation, many uses, free at frame end.
39. Use slab allocators (`slab` crate) for fixed-size objects (signal nodes, scene-graph nodes).
40. Use `SmallVec<[T; N]>` for small-N collections to avoid heap allocation in the common case.
41. Use `tinyvec` for stack-only-when-small collections (panicking on overflow is fine).
42. Use `compact_str::CompactString` for short strings; inline storage up to 24 B, no allocation.
43. Use `Box<[T]>` instead of `Vec<T>` for read-only owned data; avoids capacity field, smaller struct.
44. Use `Cow<'_, T>` to defer allocations; `Cow::Borrowed` is free, `Cow::Owned` only on need.
45. Reserve capacity ahead of bulk insertions: `vec.reserve_exact(n)` saves several reallocations.
46. Use `ahash::AHashMap` over `std::collections::HashMap`; ~3× faster hashing for short keys.
47. Use `FxHashMap` (rustc-hash) for non-adversarial keys; ~2× faster than ahash, no DoS resistance.
48. Use `IndexMap` only when you need insertion-order iteration; ~30% slower than HashMap otherwise.
49. Disable jemalloc `background_thread` on macOS to save ~1 MB RSS at idle.
50. `MALLOC_CONF="metadata_thp:auto,dirty_decay_ms:60000"` (jemalloc) — THP for metadata, slow purge.

## Cache lines and data layout (12)

51. Pack hot fields together; use `#[repr(C)]` and `#[repr(packed)]` (latter carefully) to control layout.
52. Reorder struct fields by size descending to minimise padding (clippy lint: `clippy::pedantic`).
53. Group by access pattern: separate hot fields into a struct of their own; cold fields into a side struct.
54. Use `#[repr(align(64))]` on hot per-thread structs; one cache line, no false sharing.
55. Use SoA (Struct of Arrays) over AoS (Array of Structs) for vectorisable data.
56. Avoid pointer chasing in hot paths; flatten linked lists into `Vec` with index references where possible.
57. Use index-based handles (u32 into a Vec) over `Box<T>`; less indirection, smaller struct, no allocation.
58. Use `slotmap` for handle-based collections; stable IDs, fast iteration, no `Box` per element.
59. Avoid `RefCell` in hot paths; the runtime borrow check is a branch + atomic-ish op.
60. Use `UnsafeCell` with documented invariants for cells that the type system cannot express.
61. Avoid `Rc`/`Arc` clones in hot paths; pass `&Arc<T>` if shared ownership is needed downstream.
62. Use `Arc::as_ptr` to compare identity without cloning; cheaper than `Arc::ptr_eq` (which clones).

## Hot loops and branch hygiene (12)

63. Use iterators (`.fold`, `.sum`, `.collect`) over manual loops; LLVM auto-vectorises iterators reliably.
64. Hoist invariant computation out of loops; the optimiser usually does this, but verify in `cargo asm`.
65. Use `slice::chunks_exact` over `slice::chunks` for SIMD-friendly inner loops.
66. Replace `if let Some(x) = self.field { ... }` with `if let &Some(x) = ...` when copy-eligible.
67. Replace `match` on Option with `.map`/`.and_then`/`.unwrap_or_else` for cleaner LLVM IR.
68. Use `[u8; N]` not `Vec<u8>` for fixed-size buffers; constant indexing, no bounds-check at runtime.
69. Pre-compute lookup tables for hot transformations (sin/cos approximations, color-space conversions).
70. Use `std::hint::black_box` only in benchmarks, never production; it disables optimisation.
71. Use `unreachable_unchecked` only behind audited safe wrappers with an assertion in debug builds.
72. Use `assume!` (clippy / nightly) to communicate invariants to the optimiser without panic code.
73. Use `bytemuck::cast_slice` for typed-to-byte casts; safe and zero-cost.
74. Use `slice::iter().copied()` over `iter().cloned()` for `Copy` types; identical for `Copy`, faster type-checked.

## SIMD opportunities (10)

75. Use `std::simd` (nightly) or `wide`/`packed_simd` (stable) for vectorisable inner loops.
76. SIMD for color premultiplication in image decode pipeline; ~3× on AVX2.
77. SIMD for alpha compositing in software rasterisation; ~4× on AVX2.
78. SIMD for UTF-8 validation: `simdutf` crate; ~10× over std for large strings.
79. SIMD for JSON parsing: `simd-json` crate; ~2–3× over `serde_json` for big payloads.
80. SIMD for memchr/find: `memchr` crate already uses SIMD; ensure it's the path you take.
81. SIMD for hash combiners: `ahash` uses AES-NI when available; verify with `cpuid` at startup.
82. SIMD for matrix multiply on Skia paths: native to Skia; verify the build picked up `SK_HAS_AVX2`.
83. Disable AVX-512 on consumer CPUs (Ice Lake / Tiger Lake) where it down-clocks the package.
84. Use NEON intrinsics for ARM hot paths; identical patterns to AVX2 for typical color math.

## Atomics and synchronisation (12)

85. Use `Ordering::Relaxed` for counters that don't need ordering with other state; ~10× faster than SeqCst on x86.
86. Use `Ordering::Acquire`/`Release` for typical synchronisation; SeqCst is rarely needed.
87. Use `parking_lot::Mutex` over `std::sync::Mutex`; ~5× faster uncontended, no poisoning surprise.
88. Use `parking_lot::RwLock` over `std::sync::RwLock`; better behaviour under contention.
89. Use `crossbeam::channel` over `std::sync::mpsc`; faster, supports `select`, no allocations on send.
90. Use `flume` channel as a smaller alternative; ~equal perf, half the binary size.
91. Use SPSC queues (`rtrb`, `crossbeam_queue::ArrayQueue`) for one-producer-one-consumer cases; lock-free.
92. Use MPMC queues only when needed; SPSC/MPSC are 2–4× faster.
93. Use `arc_swap::ArcSwap` for hot read/cold write data; readers never block.
94. Use `event-listener` for sleep-wait patterns over `std::thread::park`; integrates with async.
95. Use thread-local storage for per-thread scratch buffers; `thread_local!` macro, ~5 ns access.
96. Avoid `Mutex` around things that need lock-free patterns; profile, don't guess.

## Allocations to eliminate (12)

97. Avoid `format!` in hot paths; use `write!` to a reusable `String` buffer cleared per frame.
98. Use `itoa` and `ryu` crates for integer/float formatting; ~10× faster than `format!`.
99. Avoid `to_string()` on temporaries; use `Cow` or `&str` references.
100. Avoid `Vec::collect()` when iterators suffice; lazy evaluation skips the allocation entirely.
101. Avoid `clone()` of `String` or `Vec`; consider whether borrow or `Cow` works.
102. Pool short-lived buffers: per-thread `Vec<u8>` reused across calls.
103. Use stack arrays for small known-bounded data: `[u8; 256]` over `Vec::with_capacity(256)`.
104. Use `BytesMut` from `bytes` crate for IPC buffers; reference-counted slicing without copying.
105. Use `arrayvec::ArrayVec<T, N>` for stack-only collections with a hard upper bound.
106. Avoid `Box<dyn Trait>` allocations in hot paths; use generics or enum dispatch.
107. Avoid `format_args!` capture lifetimes that force heap allocation; use direct `write!` calls.
108. Audit `cargo bloat` regularly for unintended monomorphisation explosions.

## String handling (10)

109. Use `&str` over `String` in function signatures unless ownership transfer is meaningful.
110. Use `compact_str::CompactString` for short, stored strings; inline storage avoids allocation.
111. Use `lasso::Spur` for interned strings; one u32 per interned key, hash-based deduplication.
112. Use `string_cache::Atom` for ubiquitous interned strings (CSS-like atoms); proven at scale in Servo.
113. Use `bstr::BStr` for byte strings without UTF-8 validation overhead.
114. Use `tinystr` crate for known-short ASCII strings (locale tags, language codes); zero allocation.
115. Avoid repeated `to_lowercase()` calls; lowercase once, store.
116. Use `unicase::UniCase` for case-insensitive comparison without allocation.
117. Use `&str::starts_with(b"...")` over creating a slice and comparing.
118. Use `b"..."` byte literals for ASCII-only string constants.

## Collections and iteration (10)

119. Use `Vec::extend_from_slice` over `for x in slice { vec.push(x); }`; vectorised when type allows.
120. Use `Vec::truncate(0)` then push to reuse capacity over `Vec::clear()` then push (`clear` is the same actually; verify).
121. Use `BinaryHeap` for priority queues; never sort a Vec on every insertion.
122. Use `BTreeMap` only when you need ordered iteration; hash maps are 2–4× faster for typical access.
123. Use `IndexMap` only for insertion-order iteration; ~30% overhead.
124. Use `dashmap` for concurrent-mutation maps; sharded locks, scales with cores.
125. Use `evmap` for read-heavy concurrent maps; readers never block.
126. Iterate slices with `.iter()` not by index `for i in 0..len`; bounds-check elimination is more reliable.
127. Use `Iterator::peekable()` sparingly; the wrapper overhead is real.
128. Use `chunks_exact` and a separate remainder loop over `chunks`; the optimiser handles SIMD better.

## Async and scheduling (12)

129. Use a dedicated UI thread; do not run UI work on the tokio worker pool.
130. Set the UI thread to time-constraint policy on macOS; pthread_setspecific equivalents.
131. Pin layout/render to one or two CPUs to reduce migration overhead.
132. Use `tokio::task::yield_now()` to give other tasks a chance after long compute steps.
133. Use `tokio::select!` for racing tasks; avoid manual `Future::poll` plumbing.
134. Use bounded channels (`mpsc::channel(N)`) over unbounded; backpressure is correctness.
135. Avoid `tokio::spawn` in hot paths; allocates a task; consider `JoinSet` for batched spawns.
136. Use `LocalSet` + `spawn_local` for `!Send` tasks; avoids unnecessary `Mutex` wrapping.
137. Use `futures::stream` for natural backpressure on producer-consumer pipelines.
138. Disable tokio's runtime work-stealing for thread-per-core hot paths; pin tasks explicitly.
139. Use `async-channel` for cross-runtime channels; works in both tokio and smol contexts.
140. Avoid `Mutex::lock().await` patterns in hot paths; redesign for ownership over shared mutation.

## I/O and syscalls (12)

141. Use `mmap` for read-only assets; one syscall, copy-on-read, OS handles caching.
142. Use `pread`/`pwrite` for positioned I/O without seek; one syscall instead of two.
143. Use `io_uring` (via `glommio` or `tokio-uring`) on Linux for high-throughput; avoid for trivial cases (overhead).
144. Use `IOCP` (default on Windows via tokio) for async I/O; the OS-native model.
145. Use `kqueue` (default on macOS via tokio) for async I/O.
146. Batch small writes via `BufWriter`; cap the buffer at 64 KiB.
147. Use `sendfile` on Linux for file-to-socket transfer; zero-copy.
148. Use `splice`/`tee` on Linux for pipe-to-pipe transfer; zero-copy.
149. Use `O_DIRECT` only with measurement; bypasses page cache and is often slower.
150. Use `fadvise(WILLNEED)` to hint sequential reads; OS reads ahead.
151. Use `fadvise(DONTNEED)` after streaming reads; frees page cache.
152. Use `sync_file_range` over `fsync` when only data ordering matters; faster, weaker guarantee.

## QuickJS and JS hot paths (15)

153. Pre-compile bytecode at build time; ship `.qbc` artefacts, not text JS.
154. Cache compiled bytecode per app version; invalidate by content hash.
155. Reuse the same `Realm` across calls when possible; realm creation is ~1 ms.
156. Avoid creating `JsObject` per call; reuse pre-allocated singleton objects for shared state.
157. Use `JsContext::call_with_args` over `eval` for known function calls; ~10× faster.
158. Avoid string allocation across the FFI boundary; use indices into pre-interned tables.
159. Use TypedArrays (`Uint8Array`) for binary data; zero-copy slices into Rust buffers.
160. Use `SharedArrayBuffer` only when needed (and never for untrusted realms — covered in security).
161. Avoid recursive JS calls; QuickJS has a bounded stack and recursive trees are slow.
162. Use the `intrinsic_BaseObjects` cache; share primordials across realms when safe.
163. Cap GC frequency by tuning the allocation threshold; `JS_SetMaxStackSize` and `JS_SetMemoryLimit`.
164. Run GC explicitly at idle (between frames); avoids triggering during frame work.
165. Use `JsValue::tag_int` patterns to detect small ints without allocation.
166. Avoid `for...in` loops in JS hot paths; ~5× slower than `for (let i = 0; i < n; i++)`.
167. Avoid `arguments` and rest parameters in hot JS; allocates an array per call.

## Skia and GPU encoder (15)

168. Pre-record `SkPicture` for stable subtrees; replay is much cheaper than re-recording.
169. Use `SkSurface::makeImageSnapshot` to cache rendered subtrees as textures.
170. Set `SkPaint::setAntiAlias(false)` on visually-AA-irrelevant draws; ~30% faster lines and fills.
171. Use `SkBlendMode::kSrcOver` (default) over more expensive blend modes when transparency isn't needed.
172. Cap text glyph atlas to 1024×1024; spills to texture sub-allocations.
173. Reuse `SkPaint` objects across draws; allocation is non-trivial.
174. Use `SkRRect` over a path with rounded corners; specialised codepath, ~2× faster.
175. Use `SkPath::IsConvex` to take the convex codepath; non-convex requires tessellation.
176. Pre-bake shader cache (`SkSL` "skp" cache) at build time; eliminates first-use compilation jank.
177. Use `GrContext::flushAndSubmit` once per frame, not per draw.
178. Use damage rects: only redraw regions whose subtree state changed.
179. Use a single `GrContext` per renderer thread; cross-thread sharing has GPU sync cost.
180. Render to a smaller surface and `SkBitmap::scale` for HiDPI when full resolution isn't visible.
181. Use Vello (when stable) for path-heavy scenes; 2–5× faster than Skia on those workloads.
182. Use Skia's GPU backend (Metal/Vulkan/D3D12) over the CPU rasteriser; orders of magnitude faster.

## Layout and Taffy (8)

183. Cache layout results per node; only recompute when input changes.
184. Mark nodes layout-dirty as part of the reactive graph; avoid full retraversal.
185. Use `taffy::TraversalCache` to amortise layout across frames.
186. Avoid layout in animation hot paths; animate transforms, not flex-basis.
187. Use a single layout pass per frame; never per-event.
188. Bound layout depth; flag nesting > 50 as a warning.
189. Use `display: contents`-equivalent for purely structural wrappers; skips layout entirely.
190. Pre-compute layout for static subtrees at build time; emit as constant `LayoutCache`.

## IPC and plugin call boundary (12)

191. Use rkyv for host↔plugin hot path; zero-copy reads, no validation in trusted-process mode.
192. Pin plugin worker threads to non-UI cores; UI thread stays at 60+ FPS.
193. Use shared-memory ringbuffers for high-frequency events; bypass syscalls entirely.
194. Use `eventfd` (Linux) for cross-thread wakeup; cheaper than condvar.
195. Use `WaitOnAddress` (Windows) for futex-equivalent waits.
196. Use Mach ports (macOS) for cross-process IPC; faster than Unix sockets in some cases.
197. Coalesce per-frame plugin updates into a single batch; one IPC call per frame, not many.
198. Avoid plugin calls during animation hot paths; queue and apply at frame boundary.
199. Use capability tokens (u32) over names (String) for IPC ops; integer comparison.
200. Allocate IPC buffers from a slab pool; per-message allocation is wasted work.
201. Use `MAP_HUGETLB` for large shared-memory regions on Linux; reduces TLB pressure.
202. Use `cache-line-aligned` slot allocation in ringbuffers; avoid false sharing between producer and consumer.

## Asset loading (8)

203. mmap asset bundles; OS handles paging, sharing, eviction.
204. Content-address asset paths via SHA-256; deduplicate identical assets across apps.
205. Use `zstd -19` for assets with long lifetimes; ~30% better than gzip, decode is ~500 MB/s.
206. Pre-decompress and cache assets after first load; keep decompressed in memory if RAM allows.
207. Lazy-load assets only when scrolled into view; use a virtualised scroll model.
208. Bundle assets as a single archive opened once; avoids thousands of small-file syscalls.
209. Use a perfect hash (`phf`) for static asset name → offset; built at compile time.
210. Use `MADV_RANDOM` on asset bundles after first scan; OS won't read-ahead unnecessary chunks.

## Fonts and glyph cache (6)

211. Bundle a single curated font set; subset to the glyph ranges actually used.
212. Pre-rasterise common glyphs at build time; ship them in the asset bundle.
213. Use a single shared glyph atlas across the process; one texture upload.
214. Use SDF (signed distance field) text for sub-pixel positioning at any size; one texture per font.
215. Use MSDF for higher quality at extreme sizes; modest texture-size penalty.
216. Cache shaped runs (HarfBuzz output) per (text, font, size) tuple; reshaping is the slow path.

## Logging and tracing in hot paths (6)

217. Filter at compile time with `tracing`'s `LevelFilter`; rejected events have ~5 ns cost.
218. Use `tracing::event!` over `tracing::info!` for sub-millisecond cost-aware paths.
219. Use a binary log channel for per-frame events; format off-thread.
220. Avoid `format!` inside `tracing` calls in hot paths; use `field = ?value` lazy formatting.
221. Sample rather than log every event; `tracing-subscriber`'s `Sampler` reduces volume by 100×.
222. Use OTel only for boundary events; never for per-frame internal events.

## Startup and first-frame (12)

223. Pre-touch the heap with a 4 MiB allocation in `main()`; reduces page-fault jitter at first frame.
224. Eagerly initialise GPU surface in parallel with JS init; saves ~5 ms.
225. Pre-load shared fonts at startup, not on first text render.
226. Pre-compile JS bytecode at install time; cached on disk.
227. Pre-warm the IPC channel handshake during splash screen.
228. Use `mmap` over `read` for the binary itself; lazy paging from disk.
229. Defer non-critical work (telemetry, update check) to after first frame.
230. Show a static splash from a pre-cached image; first paint at < 30 ms.
231. Use `MAP_POPULATE` on critical mmap regions to prefault.
232. Set `RLIMIT_NOFILE` high enough at startup to avoid scaling later (saves a syscall).
233. Pre-allocate per-frame buffer pool; first animation frame doesn't allocate.
234. Use `LOAD_LIBRARY_SEARCH_SYSTEM32` on Windows to avoid PATH walk on dependency load.

## Misc Rust idioms (12)

235. Use `?` for error propagation, not `match` ladders; LLVM optimises `?` better.
236. Use `Vec<u8>::new()` over `vec![]`; both are zero-cost but the former is grep-friendly.
237. Use `if let` chains over deeply-nested `match`; readable and equally efficient.
238. Use `impl Trait` for return positions; avoids monomorphising callers when the trait is internal.
239. Use `&dyn Trait` for stable trait-object boundaries; avoids monomorphising on every type.
240. Use `Pin<&mut T>` only when you actually need pinning; usually you don't.
241. Use `MaybeUninit<T>` for genuinely-late-initialised fields; safer than `mem::uninitialized`.
242. Use `mem::replace` to swap a value out of a struct without cloning.
243. Use `mem::take` for `Default` types; same idea, less typing.
244. Use `Cow<'_, [T]>` for "borrowed unless modified" patterns.
245. Use `Box<[T]>` for owned slice (no capacity, smaller).
246. Audit `cargo bloat` releases; spot unintended monomorphisation.

Total items: 246. Use the categories as a triage: pick the area you're optimising, scan, apply.

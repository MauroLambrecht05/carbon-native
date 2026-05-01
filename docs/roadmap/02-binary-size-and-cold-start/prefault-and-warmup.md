# Prefault and warmup

A small, focused win. Cold-start has a hidden cost that's not visible in the kernel-startup code path: page faults on the bytecode region. The first time the kernel reads a byte of the bundled JS bytecode, the OS faults the page in from disk (cold cache) or from the page cache (warm cache). For a typical bundle, that's 100–300 page faults during the first frame's JS execution.

Each soft page fault is around 1–3 microseconds on a warm cache. Each cold-disk fault is around 5–10 microseconds. For a typical bundle, this adds 0.5–3 milliseconds to the first-frame path. Not huge, but visible — and recoverable.

The fix is one of `MADV_POPULATE_READ` (Linux 5.14+), `PrefetchVirtualMemory` (Windows), or a manual first-touch loop on a worker thread (macOS, where there's no exact equivalent).

This file describes when to do this, what to fault in, and what the expected savings are.

## What it does

When the kernel finishes loading the bundle (`mmap`s the `.qbc.zst`, decompresses it into a buffer, hands the buffer to QuickJS), it knows the bundle's memory range. Right after `init()` returns and before the first frame, the kernel spawns a worker thread that touches every page of the bundle's memory range — reading one byte from each page is enough to fault it in.

The worker thread runs in parallel with the kernel's event-loop bootstrap. Cold-start to first frame is unblocked. By the time the first frame's JS code runs, the bundle is already in RAM with no page faults to wait for.

## When this actually helps

The win is most visible on:

- **Cold-cache launches**: first launch after reboot, or after the user hasn't run the app in a long time. Disk I/O dominates; prefetching means that I/O happens in parallel with kernel bootstrap, not during the first frame.
- **Bundles over 200 KB**: small bundles fit in a couple of pages and don't show meaningful prefault wins. Most real apps have bundles in the few-MB range, where this matters.
- **Slow disks**: HDDs (still around in some installations), older SSDs, network filesystems, slow USB drives. NVMe SSDs are fast enough that the win is small.

The win is invisible on:

- **Warm-cache repeated launches**: the OS already has the pages in cache; faulting is just TLB-update cost (sub-microsecond).
- **Very small bundles**: the few-page case.
- **macOS** without manual implementation: macOS's first-touch loop is what we'd use, but it's not as efficient as Linux's `MADV_POPULATE_READ` (which faults synchronously without doing the read). The macOS version still helps but less.

Realistic estimate: **2–6 ms saved on first-frame cold cache for a typical app**. Not huge but a clean win.

## What else to prefault

The bytecode is the obvious candidate. Other candidates with smaller individual wins:

- **The asset bundle** (per `05-build-pipeline/asset-pipeline.md`). If the app loads images / fonts / etc. in the first frame, prefaulting their content-addressed blocks saves first-image-display time.
- **The shader cache** (when the canvas plugin is loaded). If the user has run the app before and the shader PSO cache exists, prefaulting it removes shader compile/load latency.
- **The font glyph atlas** if pre-warmed (a separate optimization in `07-renderer/glyph-cache-and-fonts.md`).

Each of these is small. Together they might add another 2–5 ms savings, depending on the app.

## The implementation

Three platform branches:

```rust
// Linux (kernel 5.14+)
#[cfg(target_os = "linux")]
fn prefault(addr: *const u8, len: usize) {
    unsafe {
        libc::madvise(addr as *mut _, len, libc::MADV_POPULATE_READ);
    }
}

// Windows
#[cfg(target_os = "windows")]
fn prefault(addr: *const u8, len: usize) {
    let entry = WIN32_MEMORY_RANGE_ENTRY {
        VirtualAddress: addr as *mut _,
        NumberOfBytes: len,
    };
    unsafe {
        PrefetchVirtualMemory(GetCurrentProcess(), 1, &entry, 0);
    }
}

// macOS — no kernel-level helper; manual first-touch
#[cfg(target_os = "macos")]
fn prefault(addr: *const u8, len: usize) {
    let mut volatile_sink: u8 = 0;
    let page_size = 16 * 1024; // Apple Silicon page size
    let mut p = addr;
    let end = unsafe { p.add(len) };
    while p < end {
        volatile_sink ^= unsafe { *p };
        p = unsafe { p.add(page_size) };
    }
    // Force the compiler to not optimize out the reads
    std::hint::black_box(volatile_sink);
}
```

The `volatile_sink` trick on macOS forces the compiler to actually do the read; without it, the compiler might dead-code-eliminate the loop.

The code lives behind a feature flag or just a runtime branch. Spawn from `init()`'s tail:

```rust
fn init() {
    let bundle = load_bundle();
    // ... other init ...
    let bundle_addr = bundle.as_ptr();
    let bundle_len = bundle.len();
    std::thread::spawn(move || {
        prefault(bundle_addr, bundle_len);
    });
    // continue to event loop ...
}
```

Total code: under 50 lines including platform branches. Effort: half a day to land, half a day to test on each platform.

## Verification

Verifying the win is "first-frame is a few milliseconds faster" — only visible with Tracy zones (`tracy-instrumentation.md`) and a controlled benchmark. Because the win is small and only matters on cold cache, it's the kind of thing you measure once with a controlled rig and then trust.

CI test: not really worth it. The variance in cold-cache benchmark runs is larger than the win, so a CI assertion would be flaky. Manual verification at landing time is enough.

## What we shouldn't prefault

- **Code pages of the kernel itself.** Already in memory by the time we'd be doing this; no benefit.
- **Plugin DLLs that aren't loaded.** They get loaded when needed; pre-loading them defeats the purpose.
- **The OS event loop's structures.** That's `tao`'s problem; outside our scope.

## What this is NOT

This is **not** about preloading data over the network or pre-fetching from URLs. It's about *page-level* prefaulting — taking already-mapped memory and ensuring it's resident.

It's also not about RAM compression, swap behavior, or NUMA — all of those are OS-level concerns we don't try to influence.

## Open sub-questions

1. **Is the win actually big enough to bother with?** Measure once with Tracy. If the savings are under 1 ms, deprioritise. If they're 3+ ms, it's worth the half-day to land.
2. **Does the worker thread's CPU usage affect first-frame latency?** Probably not — modern multi-core CPUs have spare cores during init. But on a single-core CPU (rare nowadays), the worker thread competes for CPU. Mitigation: run the prefault thread at low priority. `std::thread::Builder::new().spawn_with_priority(low)` (or platform equivalent).
3. **What if the bundle hasn't been mmap'd?** The `.qbc.zst` is currently decompressed into a regular `Vec<u8>`, not mmap'd. Anonymous memory pages are still subject to faults (zero-fill faults), so prefault still helps. But the win is smaller than the file-backed case.
4. **Does this work on aarch64-windows?** Yes; PrefetchVirtualMemory is platform-native.

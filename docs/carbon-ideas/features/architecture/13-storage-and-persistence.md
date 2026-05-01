# 13 — Storage and Persistence

Local-first apps live or die on the storage layer. The choice cascades into schema migration ergonomics, query patterns, sync, and crash safety.

---

## D-120 — Storage primitive

**Decision.** Embedded database choice.

**Options.**
- **SQLite** (relational, mature, ubiquitous).
- **LMDB** (memory-mapped KV).
- **Redb** (Rust-native KV, transactional).
- **sled** (Rust KV, beta-quality).
- **Custom append-only log**.

**Tradeoff matrix.**

| Option | Maturity | Query model | Crash safety | Memory model |
|---|---|---|---|---|
| SQLite | ++ | SQL | ++ | Page cache |
| LMDB | ++ | KV | + | mmap |
| Redb | + | KV | + | mmap |
| sled | 0 | KV | 0 | LSM |
| Custom log | n/a | Append only | depends | mmap or buffered |

**Deep dive.**

SQLite is the default for any general-purpose persistence. It is the most-deployed database in the world, has excellent crash safety with WAL mode, and provides SQL — the right query language for relational data. The cost is some FFI complexity (Rust bindings via `rusqlite` or `sqlx`).

For pure KV workloads (caches, blob stores), LMDB or Redb is faster and simpler. Redb is pure Rust which avoids the FFI; LMDB is C but battle-tested.

sled has perf wins but its on-disk format isn't yet considered stable; not a v1 choice.

Carbon's storage is mixed: relational app data benefits from SQL; per-plugin blob stores want KV. Use SQLite for relational, Redb for KV.

**Verdict.** **SQLite for relational, Redb for KV.**

**Confidence.** High. **Rank.** ★★★

---

## D-121 — Schema migrations

**Decision.** How are SQLite schemas evolved?

**Options.** Diesel (compile-time-checked); sqlx (compile-time-checked queries); refinery (migration runner); hand-rolled.

**Deep dive.**

Diesel's compile-time checking is appealing but locks the schema to Rust types. Sqlx's macro-driven query checking is similar with better ergonomics. Refinery is just a migration runner (versioned `.sql` files). Hand-rolled migrations are simple but easy to get wrong.

For Carbon, the right pattern is sqlx for query type-safety plus refinery for migrations. Each plugin owns its schema namespace; migrations are versioned and signed alongside the plugin code.

**Verdict.** **sqlx + refinery; per-plugin schema namespace.**

**Confidence.** High. **Rank.** ★★

---

## D-122 — Concurrency mode

**Decision.** SQLite WAL, rollback journal, or in-memory?

**Options.** WAL (concurrent reads, single writer); rollback journal (default, slower); MEMORY (volatile).

**Deep dive.**

WAL is the right choice for any multi-reader scenario. It allows concurrent reads with one writer; the writer appends to a separate WAL file, periodically checkpointing back to the main DB. Rollback journal blocks all readers during writes.

In-memory mode is for tests and ephemeral state; not appropriate for primary storage.

Tune `synchronous=NORMAL` for performance, `synchronous=FULL` for correctness-critical paths (financial data, etc.).

**Verdict.** **WAL, single writer, many reader.**

**Confidence.** High. **Rank.** ★★★

---

## D-123 — Encryption at rest

**Decision.** Encrypt the SQLite file or trust OS-level FDE?

**Options.** SQLCipher (encrypted SQLite); OS FDE only; per-row application-level.

**Deep dive.**

OS-level full-disk encryption (FileVault, BitLocker, LUKS) is the baseline assumption. Above it, application-level encryption protects against scenarios where FDE is off (rare on modern OSes), where backups land on unencrypted media, or where law-enforcement compels FDE keys.

SQLCipher is a drop-in encrypted SQLite. The key comes from the OS keystore (Keychain / DPAPI / Secret Service). The cost is ~5–10% perf and a separate library dependency.

For most Carbon apps, OS FDE is sufficient. Apps handling regulated data (health, finance) opt into SQLCipher via a config flag.

**Verdict.** **OS FDE default; SQLCipher opt-in for regulated data.**

**Confidence.** Medium. **Rank.** ★★

---

## D-124 — Sync vs async access

**Decision.** Block on storage, or wrap in async?

**Options.** Sync-only (blocking calls); async-only (`spawn_blocking` underneath); hybrid.

**Deep dive.**

SQLite's API is synchronous. The cleanest async pattern is to wrap calls in `tokio::task::spawn_blocking`, which moves them to a dedicated blocking thread pool. This avoids stalling the async runtime's worker threads.

The cost: each call has a thread-pool dispatch overhead (~5–20 µs). For batch operations, prepare a transaction and run it on a dedicated DB thread.

**Verdict.** **Async wrapper, `spawn_blocking` underneath; dedicated DB thread for hot transactions.**

**Confidence.** High. **Rank.** ★★

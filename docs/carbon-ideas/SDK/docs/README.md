# Carbon SDK — Documentation

The numbered files in this folder are the canonical reference for the
Carbon plugin contract. Read them in order if you're new; jump to the
topic you need otherwise.

| #  | File                                                                | Topic                                                       |
|----|---------------------------------------------------------------------|-------------------------------------------------------------|
| 01 | [`01-plugin-abi.md`](01-plugin-abi.md)                              | Exported symbol, host/plugin v-tables, panic safety, struct_size |
| 02 | [`02-permission-model.md`](02-permission-model.md)                  | Capability declaration, granting, runtime enforcement       |
| 03 | [`03-ipc-protocol.md`](03-ipc-protocol.md)                          | Wire framing, MessagePack payloads, error envelope, backpressure |
| 04 | [`04-lifecycle-and-hot-reload.md`](04-lifecycle-and-hot-reload.md)  | Load → Ready → Suspend → Reload → Unload; Persist trait     |
| 05 | [`05-resource-handles.md`](05-resource-handles.md)                  | Opaque IDs, type tags, finalisation, leak detection         |
| 06 | [`06-devtools-integration.md`](06-devtools-integration.md)          | Counters, histograms, log streams, custom panels            |
| 07 | [`07-versioning.md`](07-versioning.md)                              | ABI / wire / SDK semver; compatibility matrix               |
| 08 | [`08-inter-plugin-rpc.md`](08-inter-plugin-rpc.md)                  | Addressing, permissions, deadlock avoidance                 |
| 09 | [`09-threading-model.md`](09-threading-model.md)                    | Plugin runtime, sync vs async, cancellation, blocking pool  |
| 10 | [`10-manifest-schema.md`](10-manifest-schema.md)                    | Full `plugin.toml` reference                                |

For the bigger picture, start with
[`../ARCHITECTURE.md`](../ARCHITECTURE.md). For working code, open
[`../examples/system-info-app/`](../examples/system-info-app/).

## How these documents are written

Each file follows the same shape:

1. **What** — the contract, in concrete terms.
2. **How** — code snippets in Rust and (where it differs) Zig.
3. **Why** — alternatives considered, with the rationale for the choice.

If you find an alternative that's not weighed, that's a documentation
bug — open an issue. Decisions ageing without their reasoning is how
ABIs rot.

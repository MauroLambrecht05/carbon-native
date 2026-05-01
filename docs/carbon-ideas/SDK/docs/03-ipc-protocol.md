# 03 — IPC Protocol

The IPC protocol is the wire between three actors:

- **TS bundle** (the app) — speaks to the host over a duplex framed pipe.
- **Host** — routes between TS and plugins, owns the runtime.
- **Plugin** — speaks via the v-table; messages are delivered as
  in-memory `CarbonCall` / `CarbonEvent` structs, not bytes on a wire.

The wire format described here applies to the **TS ↔ host** pipe and to
inter-host messaging (when one Carbon process talks to another, e.g.
during hot reload). Plugin-side messaging is in-memory but uses the
same MessagePack value model so payloads round-trip without re-encoding.

## 1. Transport

| Side          | Transport                                                    |
|---------------|--------------------------------------------------------------|
| TS ↔ host     | Length-prefixed binary stream over a platform-native duplex pipe (Windows: named pipe; Unix: socketpair) |
| host ↔ plugin | In-process v-table calls; no bytes in flight                 |
| host ↔ host   | Same length-prefixed format over a TCP loopback (devtools)   |

The TS runtime opens the pipe at startup; the host accepts. If the
pipe drops, the TS runtime exits — there is no reconnection logic.

## 2. Frame layout

```
+------+---------+--------------+------------+============+
|  4B  |   1B    |     1B       |    2B      |   N bytes  |
| len  | version |  msg kind    | flags / 0  |  payload   |
+------+---------+--------------+------------+============+
```

- `len`: u32, little-endian, total byte length **excluding** itself.
  Max 16 MiB per frame; larger payloads must use a handle (see
  [05-resource-handles.md](05-resource-handles.md)).
- `version`: u8, currently `1`. Both ends fix this at handshake; mismatched
  versions cause an immediate close.
- `msg kind`: u8, one of:
  | Code | Meaning              |
  |------|----------------------|
  | 0x01 | `Invoke` (TS → host) |
  | 0x02 | `Reply` (host → TS)  |
  | 0x03 | `Event` (host → TS)  |
  | 0x04 | `Subscribe` (TS → host) |
  | 0x05 | `Unsubscribe` (TS → host) |
  | 0x06 | `Cancel` (TS → host) |
  | 0x07 | `Log` (host → TS)    |
  | 0x08 | `HandleRelease` (TS → host) |
  | 0xFF | `Hello` (handshake)  |
- `flags`: reserved; must be 0 in v1.
- `payload`: MessagePack-encoded body whose shape depends on `msg kind`.

## 3. Payload shapes

### Hello (handshake)

```msgpack
{ "wire": 1, "abi": 1, "engine": "0.4.2", "client": "@carbon/runtime/0.4.2" }
```

Sent by both sides on connection. If `wire` doesn't match the receiver's
supported set, it closes the pipe.

### Invoke

```msgpack
{
  "id":   <u32, monotonically increasing per connection>,
  "addr": "<plugin>::<command>",
  "args": <any msgpack value>,
  "deadline_ms": <u32 | null>,
}
```

### Reply

```msgpack
{
  "id":  <u32, matches Invoke.id>,
  "ok":  <any | null>,         // present on success
  "err": <ErrorEnvelope | null> // present on failure
}
```

### ErrorEnvelope

```msgpack
{
  "kind":    "permission_denied" | "bad_args" | "not_found" |
             "timeout" | "cancelled" | "internal" | "<custom>",
  "message": "<human-readable>",
  "data":    <any | null>,     // structured detail for the TS side
  "trace":   "<id | null>",    // tracing span id for log lookup
}
```

The set of `kind` values is open (plugin authors may use their own),
but the seven listed are reserved by the host and have specific UI
treatment in devtools.

### Event

```msgpack
{
  "channel": "<plugin>::<event>",
  "payload": <any msgpack value>,
  "seq":     <u64, per-channel monotonic>,
}
```

`seq` lets a TS subscriber detect dropped events when the host applies
backpressure (see §6).

### Subscribe / Unsubscribe

```msgpack
{ "id": <u32>, "channel": "<plugin>::<event>", "replay": false }
```

`replay = true` requests last-value-cached events on subscribe. Only
events declared `replay = "last"` in `plugin.toml` honour this.

### Cancel

```msgpack
{ "id": <u32, the Invoke id to cancel> }
```

Best-effort. The plugin's `CancellationToken` flips; whether the
running command observes it is up to the plugin.

### HandleRelease

```msgpack
{ "id": <u64> }
```

Tells the host the TS side is done with the handle. The host calls
`handle_release` on the v-table; the plugin's `Drop` runs.

## 4. ID spaces

- `Invoke.id`: u32, per connection. Wraps; collisions are not the
  host's problem because TS waits on a `Map<id, Promise>` keyed by id —
  a wrap means the previous owner already settled.
- `Event.seq`: u64 per channel; never wraps in practice.
- `HandleId`: u64, host-allocated, unique across the host's lifetime.
  Top 16 bits are a type tag (see [05-resource-handles.md](05-resource-handles.md)).

## 5. Error model

Errors are first-class: there is no out-of-band error pipe. Every
`Invoke` produces exactly one `Reply`, success or failure. Async work
that has emitted intermediate events still terminates with a final
`Reply`.

The host never silently drops an `Invoke`. If the addressed plugin or
command does not exist, the host replies with `kind: "not_found"`.

## 6. Backpressure

- **Invoke → Reply**: bounded by the runtime's per-plugin queue.
  Configurable in `plugin.toml`:
  ```toml
  [runtime]
  command_queue_depth = 64   # default
  ```
  When full, the host replies immediately with
  `kind: "internal", data: { reason: "queue_full" }`.
- **Event → TS**: each subscription is bounded (default 256). When the
  TS consumer is slow, the host drops *oldest* events and increments a
  counter `<plugin>::events_dropped`; the next delivered event's `seq`
  jumps, so the consumer can detect the loss. An event channel may opt
  into `policy = "block"` to push back instead of drop, at the price of
  a stuck subscriber stalling the emitter — only useful for low-rate
  channels.

## 7. Why MessagePack (revisited briefly)

See [`ARCHITECTURE.md` §3](../ARCHITECTURE.md). The short answer: the
JSON object model maps directly onto every plugin SDK with zero schema
ceremony, while binary blobs and integers don't pay JSON's ASCII cost.

## 8. Debugging

`carbon dev --trace-ipc` opens a side channel that mirrors every frame
to the devtools panel as JSON (the MessagePack payload is converted to
JSON for display). Filter by `kind`, `addr`, `id`. Frames over 1 KiB
are truncated in the UI; the full bytes are kept in the ring buffer
and dumpable to disk.

## 9. Versioning the wire

The `version` byte is fixed for v1. A v2 wire would add a new byte and
the host would refuse a v1 client *unless* a compat shim is loaded. We
prefer to extend payloads (new optional MessagePack keys) than to bump
the wire — every consumer must already tolerate unknown keys (`Hello`
explicitly includes a free-form `extras` map for negotiated features).

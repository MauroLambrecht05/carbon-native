// Worker bridge for `worker fn`.
//
// The Babel plugin splits each worker function into:
//   - a registration in `<module>.workers.ts` that runs on the engine
//     thread and calls `registerWorker(id, impl)`;
//   - a UI-side proxy via `__workerProxy(id)` that posts args over the
//     IPC channel and resolves with the reply.
//
// Wire format (per call), read by the engine's worker pool:
//
//   | u32 frame-len | u8 kind | u8 flags | u16 reserved
//   | u32 call-id   | u16 id-len | utf8 worker-id | msgpack args |
//
// kind: 0x01 call, 0x02 reply, 0x03 error.

import { workerPostFrame, workerSubscribe } from "@carbon/runtime";
import { encode as msgpackEncode, decode as msgpackDecode } from "./msgpack";

const KIND_CALL  = 0x01;
const KIND_REPLY = 0x02;
const KIND_ERROR = 0x03;

interface Pending {
  resolve(value: unknown): void;
  reject(err: Error): void;
}

const pending = new Map<number, Pending>();
let nextCallId = 1;
let inboundReady = false;

function ensureInbound(): void {
  if (inboundReady) return;
  inboundReady = true;
  workerSubscribe((frame: Uint8Array) => {
    const dv = new DataView(frame.buffer, frame.byteOffset, frame.byteLength);
    const kind = dv.getUint8(4);
    const callId = dv.getUint32(8, true);
    const p = pending.get(callId);
    if (!p) return; // late reply or wrong recipient — drop
    pending.delete(callId);
    if (kind === KIND_REPLY) {
      const idLen = dv.getUint16(12, true);
      const payloadOffset = 14 + idLen;
      const payload = frame.subarray(payloadOffset);
      try {
        p.resolve(msgpackDecode(payload));
      } catch (err) {
        p.reject(err instanceof Error ? err : new Error(String(err)));
      }
    } else if (kind === KIND_ERROR) {
      const idLen = dv.getUint16(12, true);
      const payloadOffset = 14 + idLen;
      const payload = frame.subarray(payloadOffset);
      const errObj = msgpackDecode(payload) as { name?: string; message?: string; stack?: string };
      const e = new Error(errObj.message ?? "worker error");
      if (errObj.name) e.name = errObj.name;
      if (errObj.stack) e.stack = errObj.stack;
      p.reject(e);
    }
  });
}

export function __workerProxy<A extends unknown[], R>(id: string): (...args: A) => Promise<R> {
  ensureInbound();
  const idBytes = new TextEncoder().encode(id);

  return ((...args: A): Promise<R> => {
    return new Promise<R>((resolve, reject) => {
      const callId = nextCallId++;
      pending.set(callId, { resolve: resolve as (v: unknown) => void, reject });

      const argsPayload = msgpackEncode(args as unknown);
      const frame = packCallFrame(callId, idBytes, argsPayload);

      try {
        workerPostFrame(frame);
      } catch (err) {
        pending.delete(callId);
        reject(err instanceof Error ? err : new Error(String(err)));
      }
    });
  });
}

function packCallFrame(callId: number, idBytes: Uint8Array, args: Uint8Array): Uint8Array {
  const headerLen = 14;
  const frame = new Uint8Array(headerLen + idBytes.byteLength + args.byteLength);
  const dv = new DataView(frame.buffer);
  dv.setUint32(0, frame.byteLength - 4, true); // frame length excluding the length prefix
  dv.setUint8(4, KIND_CALL);
  dv.setUint8(5, 0); // flags
  dv.setUint16(6, 0, true); // reserved
  dv.setUint32(8, callId, true);
  dv.setUint16(12, idBytes.byteLength, true);
  frame.set(idBytes, headerLen);
  frame.set(args, headerLen + idBytes.byteLength);
  return frame;
}

// ---------- Engine-side registration ----------

import { workerRegister } from "@carbon/runtime";

export function registerWorker<A extends unknown[], R>(
  id: string,
  impl: (...args: A) => R | Promise<R>,
): void {
  workerRegister(id, async (frameArgs: Uint8Array): Promise<{ kind: "ok"; payload: Uint8Array } | { kind: "err"; payload: Uint8Array }> => {
    let parsedArgs: A;
    try {
      parsedArgs = msgpackDecode(frameArgs) as A;
    } catch (err) {
      return { kind: "err", payload: encodeError(err) };
    }
    try {
      const result = await impl(...parsedArgs);
      return { kind: "ok", payload: msgpackEncode(result) };
    } catch (err) {
      return { kind: "err", payload: encodeError(err) };
    }
  });
}

function encodeError(err: unknown): Uint8Array {
  if (err instanceof Error) {
    return msgpackEncode({ name: err.name, message: err.message, stack: err.stack });
  }
  return msgpackEncode({ name: "Error", message: String(err) });
}

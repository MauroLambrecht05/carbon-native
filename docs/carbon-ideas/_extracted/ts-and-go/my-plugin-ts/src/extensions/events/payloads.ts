// =============================================================================
// extensions/events/payloads.ts — wire-format event payloads.
//
// Anything that crosses the IPC boundary (or, for in-process TS plugins,
// the channel boundary) lives next to the Events impl so the codegen finds
// it by walking one folder.
// =============================================================================

export interface ClipboardChanged {
  contents: string;
  timestampMs: number;
}

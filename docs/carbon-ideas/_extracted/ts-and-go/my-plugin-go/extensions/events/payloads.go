// =============================================================================
// extensions/events/payloads.go — wire-format event payloads.
//
// Anything that crosses the IPC boundary lives here so the codegen finds
// it by walking one folder. Field tags use camelCase on the wire.
// =============================================================================
package events

type ClipboardChanged struct {
	Contents    string `json:"contents"`
	TimestampMs uint64 `json:"timestampMs"`
}

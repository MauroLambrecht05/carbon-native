// carbon-audio — Web Audio API-shaped JS bindings backed by cpal + symphonia.
//
// Architecture overview
// ---------------------
// The library is organized into six public modules that mirror the Web Audio
// spec's node taxonomy:
//
//   context   — AudioContext (device open, stream spawn, factory methods)
//   buffer    — AudioBuffer + decodeAudioData (symphonia decoder)
//   source    — AudioBufferSourceNode
//   gain      — GainNode + AudioParam automation
//   oscillator — OscillatorNode (sine / square / sawtooth / triangle)
//   analyser  — AnalyserNode (realfft-backed FFT visualization)
//   routing   — AudioParam, AudioDestinationNode
//
// The `mixer` module is crate-private: it owns the Graph, GRAPH static, and
// the render loop. All JS-visible nodes hold a NodeId and mutate the graph
// through `mixer::with_graph_mut`. The audio thread reads the graph through
// `mixer::with_graph` (or acquires the same lock in the cpal callback).
//
// Thread model
// ------------
// JS thread: single-threaded. All `Class` method calls land here.
// Audio thread: cpal callback, runs on a platform OS thread. The two sides
// share only `mixer::GRAPH` (parking_lot Mutex) and some AtomicU32/U64 fields
// inside node states. No rquickjs values cross the thread boundary.
//
// Binary size opt-in
// ------------------
// `register_audio` is gated by the caller (mini/main.rs checks
// `cfg.runtime.audio`). A binary that never calls `register_audio` still links
// the crate (it's a path dep) but cpal's device-open path is never executed,
// so there is zero cold-start cost. Typical binary size delta: ~850 KB on
// Windows (cpal WASAPI + symphonia codecs + realfft).

pub mod analyser;
pub mod buffer;
pub mod context;
pub mod gain;
pub mod oscillator;
pub mod routing;
pub mod source;

pub(crate) mod common;
pub(crate) mod mixer;

pub use analyser::AnalyserNode;
pub use buffer::AudioBuffer;
pub use context::AudioContext;
pub use gain::GainNode;
pub use oscillator::OscillatorNode;
pub use routing::{AudioDestinationNode, AudioParam};
pub use source::AudioBufferSourceNode;

use rquickjs::{Class, Ctx, Result};

/// Register every Web Audio class onto the given QuickJS context's globals.
///
/// Call this once at startup when `[runtime] audio = true` in carbon.toml.
/// The globals installed are:
///   `AudioContext`, `AudioBuffer`, `AudioBufferSourceNode`,
///   `GainNode`, `OscillatorNode`, `AnalyserNode`,
///   `AudioParam`, `AudioDestinationNode`.
///
/// After this call, user JS can write:
///   `const ctx = new AudioContext();`
///   `const osc = ctx.createOscillator();`
///   etc.
pub fn register_audio(ctx: &Ctx<'_>) -> Result<()> {
    let globals = ctx.globals();
    Class::<AudioContext>::define(&globals)?;
    Class::<AudioBuffer>::define(&globals)?;
    Class::<AudioBufferSourceNode>::define(&globals)?;
    Class::<GainNode>::define(&globals)?;
    Class::<OscillatorNode>::define(&globals)?;
    Class::<AnalyserNode>::define(&globals)?;
    Class::<AudioParam>::define(&globals)?;
    Class::<AudioDestinationNode>::define(&globals)?;
    Ok(())
}

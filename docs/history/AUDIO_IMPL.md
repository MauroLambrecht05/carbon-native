# carbon-audio Implementation Notes

## Architecture overview

```
JS thread (QuickJS)
  new AudioContext()        → opens cpal default output, spawns mixer thread
  ctx.createOscillator()    → allocates NodeId in GRAPH, returns class instance
  osc.connect(gainNode)     → adds edge in GRAPH
  osc.start()               → sends Start command via mixer channel

Audio thread (cpal callback)
  called every 2048 samples @ 48 kHz
  reads GRAPH, pulls from active sources through gain stages, writes samples
```

## Module map

| Module | Responsibility |
|---|---|
| `context.rs` | `AudioContext` class: cpal stream, factory methods, `currentTime` |
| `buffer.rs` | `AudioBuffer` class: interleaved f32 samples; symphonia decode |
| `source.rs` | `AudioBufferSourceNode`: playback state machine, loop/start/stop |
| `gain.rs` | `GainNode` + `AudioParam` automation timeline |
| `oscillator.rs` | `OscillatorNode`: sine/square/sawtooth/triangle via phase accumulation |
| `analyser.rs` | `AnalyserNode`: realfft FFT, smoothing, byte/float output |
| `routing.rs` | `AudioParam` baseline type, `AudioDestinationNode` singleton |
| `mixer.rs` | `GRAPH` static (parking_lot Mutex), render loop, node graph traversal |
| `common.rs` | Shared `NodeId`, `NodeState` helpers |

## Thread safety

- `mixer::GRAPH` is a `parking_lot::Mutex<AudioGraph>`. The JS thread holds
  it only to enqueue mutations; the audio thread holds it during the render block.
- No rquickjs values cross the thread boundary. `NodeId` is `u64` (Copy).
- The cpal callback is wrapped in `std::panic::catch_unwind` — a panic in the
  audio thread logs to stderr and silences the output rather than crashing the app.

## AudioParam automation

`AudioParam` stores a sorted `Vec<AutomationEvent>`:
- `SetValueAtTime(v, t)` — instant jump at sample time `t`
- `LinearRampToValueAtTime(v, t)` — linear interpolation
- `ExponentialRampToValueAtTime(v, t)` — exponential interpolation
- `SetTargetAtTime(target, start, τ)` — exponential approach

The mixer reads the timeline on each block, consumes expired events, and
interpolates across the current block boundary.

## Known limitations / missing Web Audio features

| Feature | Status |
|---|---|
| `ScriptProcessorNode` | Not implemented (deprecated in spec anyway) |
| `MediaElementAudioSourceNode` | Not implemented (needs `<video>`/`<audio>` elements) |
| `ConvolverNode` (reverb) | Not implemented |
| `BiquadFilterNode` | Not implemented |
| `StereoPannerNode`, `PannerNode` | Not implemented |
| `WaveShaperNode` | Not implemented |
| `DynamicsCompressorNode` | Not implemented |
| `OfflineAudioContext` | Not implemented |
| `AudioWorklet` | Not implemented |
| `mediaDevices.getUserMedia` (mic) | Not implemented |
| `IIRFilterNode` | Not implemented |

The implemented set (AudioContext, AudioBuffer, AudioBufferSourceNode, GainNode,
OscillatorNode, AnalyserNode, AudioParam) covers the majority of audio playback
and synthesis use cases for desktop apps. Filters and spatial audio ship as
separate native plugins as demand warrants.

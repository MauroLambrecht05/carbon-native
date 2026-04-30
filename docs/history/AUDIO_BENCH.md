# carbon-audio Benchmark Results

Benchmarks to be run against the audio-demo example once the full pipeline is
verified compiling. Run with:

```
.\scripts\bench-audio.ps1 -N 5
```

## Expected measurements (platform: Windows 11, DX12)

| Metric | Expected |
|---|---|
| Cold start, audio disabled (mini-counter) | ~36 ms (matches Phase 1.5δ baseline) |
| Cold start, audio enabled (audio-demo) | ~50–80 ms (+cpal device open + stream spawn) |
| cpal init delta | ~15–40 ms (one-time, after wgpu_init_lazy) |
| Binary size delta | ~1.2–1.8 MB (cpal + symphonia + realfft) |

## Binary size note

Audio adds three non-trivial crates:
- `cpal` (~400 KB on Windows — wasapi backend + ASIO stub)
- `symphonia` (~600 KB with mp3+ogg+flac+wav codecs)
- `realfft` (~150 KB)

Feature-flag tuning (disable unused symphonia codecs) can trim ~200 KB.
All decoders are dead-code stripped by LTO when `[runtime] audio = false`.

## Mixing throughput (theoretical)

The mixer processes in 2048-sample blocks at 48 kHz = 42 ms blocks.
With 8 simultaneous sources through 3 gain stages:
- Expected CPU: < 0.5% per core at 48 kHz on modern hardware
- Measured: TBD (run bench-audio.ps1 and fill in)

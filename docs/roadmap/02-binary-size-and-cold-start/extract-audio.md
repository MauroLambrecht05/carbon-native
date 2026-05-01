# Extract audio (cpal, decoders) from the kernel into `carbon-audio`

Audio support — opening output devices, decoding common audio file formats, playing back PCM streams — is currently linked into the kernel via cpal and a small set of audio-format decoders. This contributes about 0.4 MB to the kernel binary, and pays a setup cost at kernel startup whether or not the app uses audio.

The story is structurally similar to extracting wgpu (`extract-wgpu.md`): move the dependency into a plugin, expose a JSX/JS API surface from that plugin, only load it when the app declares it needs audio.

## What gets moved

Out of the kernel and into `carbon-audio`:

- The cpal Cargo dependency.
- Audio format decoders (whatever the kernel currently bundles — likely some subset of `symphonia` or hand-written WAV/MP3/OGG decoders).
- The audio output device lifecycle code.
- The audio-callback thread setup (cpal calls back from a high-priority audio thread; that machinery moves to the plugin).
- The `Web Audio`-shaped JS API surface that's currently exposed via the kernel's `carbon_js_set_global_*` calls.

What stays in the kernel: nothing audio-specific. The kernel stops knowing about audio.

## The `carbon-audio` plugin

Currently exists in the carbon-native repo as a path-dep crate at `packages/carbon-audio/`. The work is **not "create a new plugin from scratch"** — it's **"complete the extraction by removing the path-dep from the kernel."** The plugin code is in flight; the kernel just hasn't stopped statically linking it.

Crate structure (already mostly there):

```
carbon-audio/
├── Cargo.toml      # cdylib, depends on cpal, format decoders
├── src/
│   ├── lib.rs      # carbon_plugin_entry
│   ├── context.rs  # AudioContext-shape API
│   ├── nodes/      # GainNode, OscillatorNode, etc.
│   ├── decoders/
│   └── ...
├── plugin.toml     # capability declarations (audio.output)
└── tests/
```

The audio plugin is the project's reference implementation of the Web Audio-shaped JS API. App authors who want a simpler API can build on top.

## What's blocking the extraction

Per the snapshot in `00-the-frame/the-current-state.md`, the kernel still has `carbon-audio = { path = "../../packages/carbon-audio" }` as a Cargo dep, and a `register_audio()` call wired into kernel startup. The audio plugin works as a plugin in principle but has not been *removed* as a kernel dep yet.

The blockers are mostly mechanical:

1. **Demo apps assume audio works without a plugin declaration.** `audio-demo` currently runs without `[plugins.carbon-audio]` in its `carbon.toml`. After extraction, it must declare. One-line change per demo.
2. **The `register_audio()` call wires JS globals into the rquickjs context.** That registration moves into the plugin's `carbon_plugin_register` function. The kernel calls the plugin's register function automatically once the plugin is loaded.
3. **The cpal callback thread starts during kernel init regardless of audio use.** This is the current "pays setup cost at kernel startup whether or not the app uses audio" problem — fixing it is the whole point of the extraction.

## Effort estimate

Smaller than the wgpu extraction because the plugin code already exists:

- Remove the path-dep and `register_audio()` call from the kernel: 1 day.
- Update the audio plugin to register itself via `carbon_plugin_register` (probably already mostly done): 2–3 days.
- Update demo apps and tests: 1–2 days.
- CI plumbing for the audio plugin: 2–3 days (per-platform builds, signed-tar packaging).

Total: about 1–2 weeks.

## What changes for app authors

For apps that don't use audio: nothing. The plugin isn't loaded. Save ~0.4 MB.

For apps that use audio: declare `[plugins.carbon-audio]`, import audio APIs from `@carbon/plugin-audio` or whatever the JS package binding is. First audio call triggers `dlopen` of the plugin and cpal device opening (about 5–20 ms depending on the OS and audio driver).

## Latency consideration

cpal opens the audio device on the audio thread, and the audio thread is high-priority (real-time scheduling on most OSes). Lazy-loading the plugin on first audio call adds a one-time ~5–20 ms hit at the moment of first sound playback. For most apps this is fine — first sound usually happens in response to a user action, where 20 ms is invisible. For apps that need to play sound *exactly* as the app launches (a sound-effect-heavy game), the app can call something like `await audio.preload()` at startup to force the plugin load early.

Documenting this preload pattern is the only "this affects users" change.

## Format decoder strategy

A separate question: which audio formats does `carbon-audio` ship by default, and which are optional?

Today the kernel-bundled decoders are some subset of WAV/MP3/OGG/FLAC. After extraction, `carbon-audio` ships with the same set. But the plugin can be split further: a base plugin with PCM/WAV (small, tens of KB), with format-specific subplugins (`carbon-audio-mp3`, `carbon-audio-flac`, etc.) for apps that need them.

This subplugin idea is consistent with the framework's "ship only what you need" philosophy but adds plugin-management surface. v1 ships one `carbon-audio` with the full default set. Subsplitting is a v1.1+ refactor if real apps prove the demand.

## Open sub-questions

1. **What's the JS API shape?** Web Audio API (AudioContext / AudioNode etc.) is the obvious model — most JS developers know it. The plugin ships a Web-Audio-compatible shim. Apps that want a simpler shape (`audio.play("./sfx/click.wav")`) can build on top.
2. **What about MIDI input/output?** Not v1 scope. If demand appears, a separate `carbon-midi` plugin.
3. **What about microphone input?** Privacy implications; capability is `audio.input`. v1 ships output only; input is a v1.1 feature with the full capability-prompt flow.
4. **Threading model for the plugin's audio callback?** cpal's callback runs on a high-priority audio thread. The plugin's threading model has to account for this — no allocations in the callback, no locks held longer than absolutely necessary, no JS engine calls from the callback (those go through a ring buffer back to the UI thread).

These don't block the extraction; they're audio-plugin design questions to settle separately.

// audio-demo — carbon-audio Web Audio API demo.
// Plays a 440Hz sine tone on click via OscillatorNode → GainNode → destination.
// Requires [runtime] audio = true in carbon.toml.

import { mount, createPersistentSignal } from "carbon-mini-runtime";
import { createSignal } from "solid-js";
declare class AudioContext {
  readonly sampleRate: number;
  readonly currentTime: number;
  readonly destination: any;
  createGain(): any;
  createOscillator(): any;
}
function AudioDemo() {
  const [playing, setPlaying] = createSignal(false);
  const [volume, setVolume] = createPersistentSignal("audio.volume", 0.5);
  const [status, setStatus] = createSignal("ready");
  let ctx: AudioContext | null = null;
  let gainNode: any = null;
  let oscNode: any = null;
  const getCtx = () => {
    if (!ctx) {
      try {
        ctx = new AudioContext();
        gainNode = ctx.createGain();
        gainNode.gain.value = volume();
        gainNode.connect(ctx.destination);
        setStatus(`AudioContext ready — sample rate: ${ctx.sampleRate} Hz`);
      } catch (e: any) {
        setStatus(`Error: ${e?.message ?? e}`);
      }
    }
    return ctx;
  };
  const playTone = () => {
    const audioCtx = getCtx();
    if (!audioCtx) return;
    if (oscNode) {
      try {
        oscNode.stop();
      } catch {}
    }
    oscNode = audioCtx.createOscillator();
    oscNode.type = "sine";
    oscNode.frequency.value = 440;
    oscNode.connect(gainNode);
    oscNode.start();
    setPlaying(true);
    setStatus("Playing 440 Hz sine");
  };
  const stopTone = () => {
    if (oscNode) {
      try {
        oscNode.stop();
      } catch {}
      oscNode = null;
    }
    setPlaying(false);
    setStatus("Stopped");
  };
  const onVolumeChange = (delta: number) => {
    const next = Math.max(0, Math.min(1, volume() + delta));
    setVolume(next);
    if (gainNode) gainNode.gain.value = next;
  };
  return <view style={{
    padding: 24,
    gap: 16,
    display: "flex",
    "flex-direction": "column",
    background: "#ffffff"
  }}>
      <text style={{
      "font-size": 24,
      color: "#111827"
    }}>carbon-audio demo</text>
      <text style={{
      "font-size": 14,
      color: "#6b7280"
    }}>{status()}</text>

      {/* Tone controls */}
      <view style={{
      display: "flex",
      gap: 12
    }}>
        <view style={{
        "padding-left": 16,
        "padding-right": 16,
        "padding-top": 8,
        "padding-bottom": 8,
        "border-radius": 6,
        backgroundColor: playing() ? "#ef4444" : "#3b82f6",
        width: 100,
        height: 40
      }} onClick={playing() ? stopTone : playTone}>
          <text style={{
          color: "#ffffff"
        }}>{playing() ? "Stop" : "Play 440Hz"}</text>
        </view>
      </view>

      {/* Volume */}
      <view style={{
      gap: 8,
      display: "flex",
      "flex-direction": "column"
    }}>
        <text style={{
        color: "#374151"
      }}>Volume: {(volume() * 100).toFixed(0)}%</text>
        <view style={{
        display: "flex",
        gap: 8
      }}>
          {[-0.1, -0.01, 0.01, 0.1].map(delta => <view style={{
          "padding-left": 12,
          "padding-right": 12,
          "padding-top": 4,
          "padding-bottom": 4,
          "border-radius": 4,
          background: "#e5e7eb",
          width: 60,
          height: 32
        }} onClick={() => onVolumeChange(delta)}>
              <text style={{
            color: "#374151",
            "font-size": 14
          }}>{delta > 0 ? `+${delta * 100}` : `${delta * 100}`}</text>
            </view>)}
        </view>
      </view>

      <text style={{
      "font-size": 12,
      color: "#9ca3af",
      "margin-top": 8
    }}>
        OscillatorNode → GainNode → AudioDestinationNode (cpal)
      </text>
    </view>;
}
mount(() => <AudioDemo />);
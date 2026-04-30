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
    if (oscNode) { try { oscNode.stop(); } catch {} }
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
      try { oscNode.stop(); } catch {}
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

  return (
    <view class="p-6 gap-4 flex flex-col bg-white">
      <text class="text-2xl text-gray-900">carbon-audio demo</text>
      <text class="text-sm text-gray-500">{status()}</text>

      {/* Tone controls */}
      <view class="flex gap-3">
        <view
          class="px-4 py-2 rounded-md"
          style={{ backgroundColor: playing() ? "#ef4444" : "#3b82f6", width: 100, height: 40 }}
          onClick={playing() ? stopTone : playTone}
        >
          <text class="text-white">{playing() ? "Stop" : "Play 440Hz"}</text>
        </view>
      </view>

      {/* Volume */}
      <view class="gap-2 flex flex-col">
        <text class="text-gray-700">Volume: {(volume() * 100).toFixed(0)}%</text>
        <view class="flex gap-2">
          {[-0.1, -0.01, 0.01, 0.1].map((delta) => (
            <view
              class="px-3 py-1 rounded bg-gray-200"
              style={{ width: 60, height: 32 }}
              onClick={() => onVolumeChange(delta)}
            >
              <text class="text-gray-700 text-sm">{delta > 0 ? `+${delta * 100}` : `${delta * 100}`}</text>
            </view>
          ))}
        </view>
      </view>

      <text class="text-xs text-gray-400 mt-2">
        OscillatorNode → GainNode → AudioDestinationNode (cpal)
      </text>
    </view>
  );
}

mount(() => <AudioDemo />);

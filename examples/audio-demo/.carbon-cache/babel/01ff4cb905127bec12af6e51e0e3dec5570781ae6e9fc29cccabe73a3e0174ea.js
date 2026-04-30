import { createComponent as _$createComponent } from "carbon-mini-runtime";
import { effect as _$effect } from "carbon-mini-runtime";
import { memo as _$memo } from "carbon-mini-runtime";
import { insert as _$insert } from "carbon-mini-runtime";
import { createTextNode as _$createTextNode } from "carbon-mini-runtime";
import { insertNode as _$insertNode } from "carbon-mini-runtime";
import { setProp as _$setProp } from "carbon-mini-runtime";
import { createElement as _$createElement } from "carbon-mini-runtime";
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
  return (() => {
    var _el$ = _$createElement("view"),
      _el$2 = _$createElement("text"),
      _el$4 = _$createElement("text"),
      _el$5 = _$createElement("view"),
      _el$6 = _$createElement("view"),
      _el$7 = _$createElement("text"),
      _el$8 = _$createElement("view"),
      _el$9 = _$createElement("text"),
      _el$0 = _$createTextNode(`Volume: `),
      _el$1 = _$createTextNode(`%`),
      _el$10 = _$createElement("view"),
      _el$11 = _$createElement("text");
    _$insertNode(_el$, _el$2);
    _$insertNode(_el$, _el$4);
    _$insertNode(_el$, _el$5);
    _$insertNode(_el$, _el$8);
    _$insertNode(_el$, _el$11);
    _$setProp(_el$, "style", {
      padding: 24,
      gap: 16,
      display: "flex",
      "flex-direction": "column",
      background: "#ffffff"
    });
    _$insertNode(_el$2, _$createTextNode(`carbon-audio demo`));
    _$setProp(_el$2, "style", {
      "font-size": 24,
      color: "#111827"
    });
    _$setProp(_el$4, "style", {
      "font-size": 14,
      color: "#6b7280"
    });
    _$insert(_el$4, status);
    _$insertNode(_el$5, _el$6);
    _$setProp(_el$5, "style", {
      display: "flex",
      gap: 12
    });
    _$insertNode(_el$6, _el$7);
    _$setProp(_el$7, "style", {
      color: "#ffffff"
    });
    _$insert(_el$7, () => playing() ? "Stop" : "Play 440Hz");
    _$insertNode(_el$8, _el$9);
    _$insertNode(_el$8, _el$10);
    _$setProp(_el$8, "style", {
      gap: 8,
      display: "flex",
      "flex-direction": "column"
    });
    _$insertNode(_el$9, _el$0);
    _$insertNode(_el$9, _el$1);
    _$setProp(_el$9, "style", {
      color: "#374151"
    });
    _$insert(_el$9, () => (volume() * 100).toFixed(0), _el$1);
    _$setProp(_el$10, "style", {
      display: "flex",
      gap: 8
    });
    _$insert(_el$10, () => [-0.1, -0.01, 0.01, 0.1].map(delta => (() => {
      var _el$13 = _$createElement("view"),
        _el$14 = _$createElement("text");
      _$insertNode(_el$13, _el$14);
      _$setProp(_el$13, "style", {
        "padding-left": 12,
        "padding-right": 12,
        "padding-top": 4,
        "padding-bottom": 4,
        "border-radius": 4,
        background: "#e5e7eb",
        width: 60,
        height: 32
      });
      _$setProp(_el$13, "onClick", () => onVolumeChange(delta));
      _$setProp(_el$14, "style", {
        color: "#374151",
        "font-size": 14
      });
      _$insert(_el$14, delta > 0 ? `+${delta * 100}` : `${delta * 100}`);
      return _el$13;
    })()));
    _$insertNode(_el$11, _$createTextNode(`OscillatorNode → GainNode → AudioDestinationNode (cpal)`));
    _$setProp(_el$11, "style", {
      "font-size": 12,
      color: "#9ca3af",
      "margin-top": 8
    });
    _$effect(_p$ => {
      var _v$ = {
          "padding-left": 16,
          "padding-right": 16,
          "padding-top": 8,
          "padding-bottom": 8,
          "border-radius": 6,
          backgroundColor: playing() ? "#ef4444" : "#3b82f6",
          width: 100,
          height: 40
        },
        _v$2 = playing() ? stopTone : playTone;
      _v$ !== _p$.e && (_p$.e = _$setProp(_el$6, "style", _v$, _p$.e));
      _v$2 !== _p$.t && (_p$.t = _$setProp(_el$6, "onClick", _v$2, _p$.t));
      return _p$;
    }, {
      e: undefined,
      t: undefined
    });
    return _el$;
  })();
}
mount(() => _$createComponent(AudioDemo, {}));
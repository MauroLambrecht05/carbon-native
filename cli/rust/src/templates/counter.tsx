// App.tsx — your starting point. Edit and `carbon dev` will hot-reload
// while preserving Solid signal values.
//
// Plain TSX with an explicit mount call. Works in every editor with
// zero setup. If you'd rather use the `@CarbonApp` directive instead,
// scaffold with `carbon init <name> --preset native`.

import { mount } from "carbon-mini-runtime";

function App() {
  return (
    <view class="app">
      <view class="hero">
        <text class="hero-title">Native desktop apps with Solid</text>

        <text class="hero-subtitle">
          A WebView-less runtime: tiny-skia paint, Taffy flexbox,
          fontdue glyphs, rquickjs JavaScript. One small binary.
        </text>

        <view class="hero-cta-row">
          <view class="btn-primary" onClick={() => {}}>
            <text class="btn-primary-text">Get started</text>
          </view>
          <view class="btn-ghost" onClick={() => {}}>
            <text class="btn-ghost-text">Read the docs</text>
          </view>
        </view>

        <view class="platform-row">
          <text class="platform-label">AVAILABLE FOR</text>
          <text class="platform-name">Windows</text>
          <view class="platform-dot" />
          <text class="platform-name">macOS</text>
          <view class="platform-dot" />
          <text class="platform-name">Linux</text>
        </view>
      </view>
    </view>
  );
}

mount(() => <App />);

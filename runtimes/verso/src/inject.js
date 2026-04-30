// Injected into every page Servo loads in our window.
//
// The carbon-client used by example apps already drives IPC through:
//   - window.ipc.postMessage(body)             — outbound
//   - window.addEventListener("carbon:ipc", …) — inbound (event.data is JSON)
//
// In the wry/WebView2 build, wry's `with_ipc_handler` provides postMessage
// natively and the host calls evaluate_script('dispatchEvent(...))') to send
// back. In Verso we don't have that primitive, so we simulate it: postMessage
// turns the call into a fetch() to a sentinel host that the Rust side
// intercepts; the JSON response is dispatched as a `carbon:ipc` event,
// preserving the existing client API exactly.
(function () {
  if (window.ipc && window.ipc.__carbon_verso) return;
  function send(body) {
    // Servo's WebResourceRequested message doesn't currently include the
    // request body (see versotile-org/verso#222). We follow tauri-runtime-verso's
    // workaround: pack the JSON envelope into the X-Carbon-Body header
    // (header values are ASCII-only, so we percent-encode the JSON).
    // Hostname must be RFC1123-valid — underscores aren't.
    const encoded = encodeURI(typeof body === "string" ? body : JSON.stringify(body));
    fetch("https://carbon-ipc.invalid/" + Date.now(), {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "x-carbon-body": encoded,
      },
    })
      .then(function (r) { return r.text(); })
      .then(function (text) {
        try {
          window.dispatchEvent(new MessageEvent("carbon:ipc", { data: text }));
        } catch (e) {
          // Some browsers reject non-string data sources; fallback to CustomEvent.
          window.dispatchEvent(new CustomEvent("carbon:ipc", { detail: text }));
        }
      })
      .catch(function (e) {
        // Surface the failure as a synthetic error envelope so pending
        // promises in carbon-client time out instead of hanging silently.
        try {
          var parsed = JSON.parse(typeof body === "string" ? body : "{}");
          var id = parsed && parsed.id;
          if (id != null) {
            var env = JSON.stringify({ id: id, error: "carbon ipc transport: " + (e && e.message) });
            window.dispatchEvent(new MessageEvent("carbon:ipc", { data: env }));
          }
        } catch (_) {}
      });
  }
  window.ipc = { postMessage: send, __carbon_verso: true };
})();

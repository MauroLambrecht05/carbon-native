export function Pane() {
  on my-plugin.ready (p) {
    console.log("ready", p.version);
  }
  return null;
}

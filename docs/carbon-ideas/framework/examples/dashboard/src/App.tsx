// Exercises: Suspense, ErrorBoundary, For, useBox, native signal,
// draw block, post-layout effect.

import { Suspense, ErrorBoundary } from "@carbon/char";
import { Header } from "./components/Header";
import { ProcessList } from "./components/ProcessList";
import { CpuPanel } from "./components/CpuPanel";

export function App() {
  return (
    <View style={{ flex: 1, padding: 16, gap: 12, background: "#0e0e10" }}>
      <Header />
      <View style={{ flexDirection: "row", gap: 12, flex: 1 }}>
        <ErrorBoundary fallback={(err, reset) => (
          <View style={{ padding: 12, background: "#3a1a1a" }}>
            <Text style={{ color: "#ff8080" }}>{String(err)}</Text>
            <Button onPress={reset}>retry</Button>
          </View>
        )}>
          <Suspense fallback={<Text style={{ color: "#888" }}>loading…</Text>}>
            <CpuPanel />
          </Suspense>
        </ErrorBoundary>

        <Suspense fallback={<Text style={{ color: "#888" }}>fetching processes…</Text>}>
          <ProcessList />
        </Suspense>
      </View>
    </View>
  );
}

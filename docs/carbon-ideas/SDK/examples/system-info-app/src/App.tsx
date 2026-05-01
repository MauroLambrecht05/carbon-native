import { View } from "@carbon/runtime";
import { Header } from "./components/Header";
import { CpuGraph } from "./components/CpuGraph";
import { ProcessList } from "./components/ProcessList";
import { HostFacts } from "./components/HostFacts";

export function App() {
  return (
    <View style={{ flex: 1, padding: 16, gap: 12, background: "#0e0e10" }}>
      <Header title="System Info" />
      <HostFacts />
      <CpuGraph />
      <ProcessList />
    </View>
  );
}

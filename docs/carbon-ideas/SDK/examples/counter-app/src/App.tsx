import { View, Text } from "@carbon/runtime";
import { Counter } from "./components/Counter";
import { Header } from "./components/Header";

export function App() {
  return (
    <View style={{ flex: 1, padding: 24, gap: 16, background: "#0e0e10" }}>
      <Header title="Counter" />
      <Counter />
    </View>
  );
}

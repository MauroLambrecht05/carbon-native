import { Counter } from "./components/Counter";

export function App() {
  return (
    <View style={{ flex: 1, padding: 24, gap: 16, background: "#0e0e10" }}>
      <Text style={{ fontSize: 22, fontWeight: 600, color: "#ffffff" }}>
        Counter
      </Text>
      <Counter />
    </View>
  );
}

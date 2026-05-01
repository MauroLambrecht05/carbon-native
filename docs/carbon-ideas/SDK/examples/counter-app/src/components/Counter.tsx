import { Button, Text, View } from "@carbon/runtime";
import { counter, increment, decrement, reset } from "../stores/counterStore";

export function Counter() {
  return (
    <View style={{ gap: 12, alignItems: "center" }}>
      <Text style={{ fontSize: 48, color: "#ffffff" }}>{counter().value}</Text>
      <View style={{ flexDirection: "row", gap: 8 }}>
        <Button onPress={decrement}>-</Button>
        <Button onPress={reset}>reset</Button>
        <Button onPress={increment}>+</Button>
      </View>
    </View>
  );
}

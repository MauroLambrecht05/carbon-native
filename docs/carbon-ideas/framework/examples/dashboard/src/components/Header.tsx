import { useBox } from "@carbon/char";

export function Header() {
  const box = useBox();

  return (
    <View ref={box.bind} style={{ paddingBottom: 8, borderBottom: 1 }}>
      <Text style={{ fontSize: 22, fontWeight: 600, color: "#fff" }}>
        Dashboard
      </Text>
      <Text style={{ fontSize: 11, color: "#666" }}>
        {() => `${box().w}×${box().h}`}
      </Text>
    </View>
  );
}

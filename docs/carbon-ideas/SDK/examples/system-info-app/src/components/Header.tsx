import { Text, View } from "@carbon/runtime";

export function Header(props: { title: string }) {
  return (
    <View style={{ paddingBottom: 4 }}>
      <Text style={{ fontSize: 22, fontWeight: 600, color: "#ffffff" }}>
        {props.title}
      </Text>
    </View>
  );
}

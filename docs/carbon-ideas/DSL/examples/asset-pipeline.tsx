// `asset(...)` resolves at build time. The hash is content-addressed,
// so two asset() calls with the same bytes dedupe to one bundle entry.

import { Image, View } from "@carbon/runtime";

const logo = asset("./logo.png");
const icon = asset("./icon.svg");
const fontInter = asset("./fonts/Inter-Regular.woff2");

export function Header() {
  return (
    <View style={{ direction: "row", gap: 8, font: fontInter }}>
      <Image src={logo} w={32} h={32} />
      <Image src={icon} w={20} h={20} />
    </View>
  );
}

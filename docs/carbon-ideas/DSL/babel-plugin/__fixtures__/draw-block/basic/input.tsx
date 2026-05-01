draw Box({ w, h }: { w: number; h: number }) {
  rect(0, 0, w, h, { fill: "#1a1a1f" });
  circle(w / 2, h / 2, 4, { fill: "#7c5cff" });
}

export function Card() {
  return <Box w={100} h={50} />;
}

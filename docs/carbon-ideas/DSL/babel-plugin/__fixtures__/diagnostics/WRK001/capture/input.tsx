import { createSignal } from "solid-js";

const [peak] = createSignal(0);

worker fn doubled(): number {
  return peak() * 2;
}

export { doubled };

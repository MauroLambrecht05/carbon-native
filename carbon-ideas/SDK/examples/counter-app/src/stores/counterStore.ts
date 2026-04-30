import { createStore } from "solid-js/store";

const [counter, setCounter] = createStore({ value: 0 });

export { counter };
export const increment = () => setCounter("value", (v) => v + 1);
export const decrement = () => setCounter("value", (v) => v - 1);
export const reset = () => setCounter("value", 0);

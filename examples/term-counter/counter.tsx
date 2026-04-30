// counter.tsx — Ink-style terminal counter for carbon-term.
//
// What's exercised:
//   - Box / Text JSX intrinsics from carbon-term-runtime
//   - createPersistentSignal: count survives HMR (--dev) reloads
//   - useInput: +/- to increment/decrement, q to quit
//   - useApp: clean exit via __ct_exit
//   - Flex layout with border, padding, colour
//   - HMR: edit the text while running — count is preserved
//
// Controls:
//   +  or ArrowUp    increment
//   -  or ArrowDown  decrement
//   r                reset to zero
//   q  or Escape     quit

import {
  render,
  Box,
  Text,
  useInput,
  useApp,
  createPersistentSignal,
} from "carbon-term-runtime";

function Counter() {
  // createPersistentSignal: value survives `--dev` HMR reloads.
  // Edit any styling in this file, save, and the count stays put.
  const [count, setCount] = createPersistentSignal("term-counter.count", 0);

  const { exit } = useApp();

  useInput((input, key) => {
    if (input === "+" || key.upArrow) {
      setCount((c: number) => c + 1);
    } else if (input === "-" || key.downArrow) {
      setCount((c: number) => c - 1);
    } else if (input === "r" || input === "R") {
      setCount(0);
    } else if (input === "q" || key.escape) {
      exit();
    }
  });

  // Colour the count: red when negative, green when positive, white at zero.
  const countColor = () => {
    const v = count();
    return v > 0 ? "green" : v < 0 ? "red" : "white";
  };

  return (
    <Box
      flexDirection="column"
      padding={1}
      borderStyle="round"
      borderColor="cyan"
      gap={1}
    >
      {/* Title row */}
      <Box justifyContent="center">
        <Text bold color="cyan">
          carbon-term counter
        </Text>
      </Box>

      {/* Count display */}
      <Box justifyContent="center" gap={1}>
        <Text>Count:</Text>
        <Text bold color={countColor()}>
          {String(count())}
        </Text>
      </Box>

      {/* Separator */}
      <Text dimColor>{"─".repeat(24)}</Text>

      {/* Controls hint */}
      <Box flexDirection="column" gap={0}>
        <Text dimColor>  +/↑  increment</Text>
        <Text dimColor>  -/↓  decrement</Text>
        <Text dimColor>  r    reset</Text>
        <Text dimColor>  q    quit</Text>
      </Box>
    </Box>
  );
}

// Mount the app. `render` returns Ink-compatible { unmount, waitUntilExit }.
const app = render(() => <Counter />);

// Wire HMR: when the bundle reloads, the runtime calls __ct_hmr_reset first,
// then re-evals the bundle. createPersistentSignal stashes the count in a
// long-lived global Map, so the new module run picks it up automatically.
app.waitUntilExit();

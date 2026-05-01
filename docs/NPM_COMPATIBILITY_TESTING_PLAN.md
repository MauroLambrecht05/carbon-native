# NPM Package Compatibility Testing Plan

## Objective
Test carbon-mini's support for three npm package categories:
1. **Pure TypeScript** (no DOM, no Node native) — should work OOB
2. **DOM packages** (require DOM APIs) — need polyfill/shimming strategy
3. **Native packages** (fs, crypto, etc.) — need Node.js API compatibility

---

## Test Matrix

### Category 1: Pure TypeScript Packages (Should Already Work)

**Candidates:**
- `uuid` (4.3 KB) — no deps
- `lodash` (70 KB) — pure JS, no DOM
- `date-fns` (32 KB) — date utilities
- `ramda` (24 KB) — functional programming
- `zod` (31 KB) — schema validation
- `nanoid` (2.4 KB) — ID generation
- `pako` (45 KB) — zlib compression

**Test Plan:**
1. Import one at a time into counter.tsx
2. Use in Solid component (e.g., generate UUIDs on click)
3. Measure: bundle size delta, build time delta
4. Verify: no runtime errors, function works correctly

**Expected:** ✅ All should work (no DOM or Node deps)

---

### Category 2: DOM Packages (Need Polyfills)

**Candidates:**
- `jquery` (86 KB) — DOM manipulation
- `react` (42 KB) — won't work without ReactDOM, but core package
- `preact` (4 KB) — lightweight React alternative
- `gsap` (60 KB) — animation (DOM-heavy)
- `three` (600 KB+) — 3D (canvas-heavy)

**Test Plan:**
1. Try importing without shims (expect errors)
2. Identify what DOM APIs are needed
3. Implement minimal shims (document, window, etc.)
4. Re-test with shims
5. Measure impact

**Expected:** ❌ Without shims. ⏳ With shims (TBD)

---

### Category 3: Native Packages (Node.js APIs)

**Candidates:**
- `fs` (built-in) — file system
- `path` (built-in) — path utilities
- `crypto` (built-in) — cryptography
- `zlib` (built-in) — compression
- `buffer` (Node.js polyfill exists)

**Test Plan:**
1. Try importing without polyfills
2. Identify Node.js APIs used
3. Use browserify/webpack shims or custom polyfills
4. Re-test with polyfills
5. Measure impact

**Expected:** ❌ Without polyfills. ⏳ With polyfills (TBD)

---

## Testing Procedure

### For each package:

```typescript
// Step 1: Add to examples/counter/package.json
{
  "dependencies": {
    "lodash": "^4.17.21"
  }
}

// Step 2: Import in counter.tsx
import { v4 as uuidv4 } from 'uuid';

// Step 3: Use in component
const [id, setId] = createPersistentSignal("app.id", uuidv4());

// Step 4: Rebuild
bun ../../cli/src/index.ts build

// Step 5: Measure
- Bundle size: dist/bundle.js size
- Bytecode size: dist/bundle.qbc.zst size
- Build time: time from start to finish
- Runtime: launch with carbon dev, verify works
```

### Metrics to collect:

| Package | Bundle Δ | Bytecode Δ | Build Δ | Status | Notes |
|---------|----------|-----------|---------|--------|-------|
| uuid | +4 KB | +6 KB | +5 ms | ✅ | baseline |
| lodash | +70 KB | +100 KB | +30 ms | ? | test |
| — | — | — | — | — | — |

---

## Success Criteria

**Pure TypeScript:** All packages work without modification
- Bundle size impact < 2x library size (due to bytecode expansion)
- Build time increase < 50 ms per package
- No runtime errors

**DOM packages:** Identify what's needed for shims
- List of required DOM APIs
- Size of shim layer
- Which packages are worth supporting

**Native packages:** Understand polyfill landscape
- Can packages use browserify shims?
- What's the size cost?
- Which packages are realistic?

---

## Expected Findings

### Pure TS (High Confidence: ✅ Works)
- Should work fine for utility libraries
- Bytecode expansion ~1.5–2x JS size is normal
- Build time scales linearly with code size

### DOM Packages (Medium Confidence: ⏳ Partial)
- Simple packages (like preact) might work with minimal shims
- Complex packages (like three, gsap) need canvas/animation APIs
- Full DOM polyfill (jsdom) too heavy for binary size

### Native Packages (Low Confidence: ❌ Difficult)
- Browserify shims exist but are large
- Some packages work (crypto-js alternatives)
- Others infeasible (true fs access)

---

## Next Steps

1. Start with pure TS category (quick wins)
2. Document findings
3. Design DOM shim strategy (minimal layer)
4. Evaluate Node polyfill feasibility
5. Report back with analysis + size/speed metrics

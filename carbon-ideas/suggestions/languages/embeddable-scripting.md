# Embeddable Scripting Languages — In-Process Plugin Layer for End Users

Eventually every framework grows a "users want to script the app" tier. The question isn't whether — it's *which language*, and *how do we sandbox it*. This file covers the realistic embeddable scripting languages, focused on Rust-host scenarios. The Wasm Component Model is a parallel answer covered in the DSL/IDL track — those are ABIs, not scripting languages.

---

## Lua (via mlua)
**Best for:** The default plugin scripting layer when you need the smallest, fastest, most-proven embeddable language available.
**Superpower:** Lua fits in ~200 KB. Decades of embedding history in games, editors (Neovim), databases (Redis), and OSes (OpenWrt). `mlua` brings sol2-grade ergonomics to Rust — type marshalling is automatic, sandboxing is a one-liner, and LuaJIT is a credible perf escape hatch.
**Honest tradeoff:** Prototype-based OO confuses people who expect classes. 1-indexed arrays. Standard library is famously thin — anything beyond strings/tables you provide. The "Lua isn't TypeScript" complaint will be on your issue tracker forever.
**Where it plugs in (Tauri-like context):** Default plugin scripting tier for end-user customisation. Theme logic, custom commands, simple workflows. Sandbox by replacing `_ENV` with a curated table of allowed globals.
**Maturity:** Battle-tested.
**Home:** https://www.lua.org

## Rhai
**Best for:** Plugin scripting in a *pure-Rust* host where every dependency must be Rust.
**Superpower:** Pure Rust — no FFI, no `unsafe` boundary into C. Sandboxing knobs are first-class: max operations, max stack depth, function whitelists, type access controls. Trivial to expose Rust types/functions; trivial to enforce per-plugin resource caps.
**Honest tradeoff:** Slower than LuaJIT. Smaller community than Lua. Syntax is JS-flavoured but not JS — the "almost familiar" trap. Library ecosystem is small; you build what you need.
**Where it plugs in:** **The right pick when "no C dependencies in the plugin runtime" is a hard requirement** — supply-chain-conscious, security-conscious, or audit-conscious deployments. Native sandboxing without a separate process.
**Maturity:** Mature.
**Home:** https://rhai.rs

## Steel (Scheme in Rust)
**Best for:** A Lisp/macro-power scripting layer for a Rust host.
**Superpower:** Embedded Scheme: macros, continuations, contracts. Used by the Helix editor as its plugin engine. Full Scheme power available to plugin authors who want it.
**Honest tradeoff:** Pre-1.0. Smaller community. Lisp's syntax is a hiring filter — beloved by a minority, off-putting to most.
**Where it plugs in:** Plugin scripting when your power-user audience explicitly wants Lisp-grade metaprogramming. Otherwise Rhai or Lua are smoother defaults.
**Maturity:** Emerging (production in Helix).
**Home:** https://github.com/mattwparas/steel

## Janet
**Best for:** A batteries-included Lisp embeddable as a single C file.
**Superpower:** First-class PEG (parsing expression grammars) so plugins can ship parsers ergonomically. Fibers and supervisors built in. Single-file C source compiles anywhere.
**Honest tradeoff:** Niche community. Lisp syntax filter applies. Rust embedding is via FFI to the C core — fine, but adds an `unsafe` surface that Rhai doesn't have.
**Where it plugs in:** Alternative to Lua when you want richer batteries (PEG, fibers) and accept the Lisp surface. Niche but well-designed.
**Maturity:** Mature, niche.
**Home:** https://janet-lang.org

## Wren
**Best for:** A small embeddable language with conventional class-based OO.
**Superpower:** Designed expressly for embedding. Fast simple C API. Clean class-based OO without surprises. No prototype mysteries, no metatable trickery.
**Honest tradeoff:** Smaller than Lua's community by orders of magnitude. Single-author project. Less battle-tested in production.
**Where it plugs in:** Plugin scripting for teams whose users find Lua's prototype OO unfamiliar and prefer "Java-shaped without being Java."
**Maturity:** Mature, niche.
**Home:** https://wren.io

## Fennel
**Best for:** A Lispy syntax over Lua's runtime.
**Superpower:** Compiles 1:1 to Lua. Macros + immutability + Clojure-flavoured syntax with Lua's tiny runtime. Zero-cost compile-down — runs anywhere Lua runs.
**Honest tradeoff:** All Lua's runtime quirks, plus a Lisp learning curve. The intersection of "wants Lisp" ∩ "wants Lua" is small.
**Where it plugs in:** Optional Lisp frontend over a Lua plugin runtime — give Lisp-leaning users an alternative without running two interpreters.
**Maturity:** Mature.
**Home:** https://fennel-lang.org

## Gluon
**Best for:** A statically typed embeddable functional language for Rust hosts.
**Superpower:** Hindley-Milner types in a scripting language — plugins type-check before they run. Inspired by OCaml; runs in-process in Rust.
**Honest tradeoff:** Pre-1.0. Small community. Type errors in an embedded scripting language are a niche taste — most plugin authors want the dynamic feel of Lua, not a refusal to compile because their tagged union is unhandled.
**Where it plugs in:** A typed plugin tier for power users who want compile-time guarantees. Niche but compelling for security-sensitive plugin marketplaces.
**Maturity:** Emerging.
**Home:** https://gluon-lang.org

## Terra
**Best for:** Idea-level inspiration for "scriptable code-generation" layers.
**Superpower:** Lua metaprograms emit LLVM IR at runtime — write a JIT in 100 lines. Used by Ebb (a physical-simulation DSL) and as a research substrate for staged programming.
**Honest tradeoff:** Research-level activity. Don't ship it. Document the idea instead.
**Where it plugs in:** Mental model for a future "users can script low-level codegen" power tier. Nothing today.
**Maturity:** Research / low activity.
**Home:** https://terralang.org

---

## Recommendation

**Lua (via mlua) wins by default; Rhai wins when "no C in the runtime" matters.** This is the central choice and it really is binary. Lua has thirty years of embedding pedigree, the smallest runtime on the list, the largest plugin-author hiring pool, and `mlua` brings the ergonomics into Rust without ceremony. Pick Lua unless you have a specific reason not to. The specific reasons that move the needle to Rhai are: (1) supply-chain auditing forbids C in the plugin sandbox, (2) you want sandboxing knobs (op count caps, function whitelists) baked into the language rather than bolted on, or (3) you would rather grow a small new community than wrestle with Lua's prototype OO. All three are legitimate. None apply to most teams.

**Steel is the right pick for an editor-shaped framework whose users *want* Lisp.** Helix proves the model. If your framework is a code editor, an extensible IDE, a research tool — somewhere the user base self-selects toward macro-grade metaprogramming — Steel earns its slot. For a chat app, a notes tool, a productivity surface, Lua/Rhai is a much smoother sell.

**Wren, Janet, Fennel, Gluon are honourable second-tier options.** Wren is the cleanest "Java-shaped embeddable" if your users find prototypes alien. Janet is Lua's batteries-included rival with a fascinating PEG story. Fennel is Lisp-on-Lua for teams already shipping Lua. Gluon is the right answer in the narrow world where you want plugins to *type-check* before they run — almost no Tauri-like framework will need this, but if you do, you do.

**The 2026 default is layered, not single-pick.** Ship Lua via mlua as the friction-free customisation tier; ship a Wasm Component Model runtime (Wasmtime + WIT) as the sandboxed multi-language tier for plugins users distribute publicly. Lua handles "tweak my own app". Wasm handles "install someone else's plugin without trusting them." Almost every entry on this page collapses into one of those two roles. The exotic options on this page (Steel, Gluon, Terra) earn slots only when your framework's user base specifically rewards them.

**Terra is documentation, not dependency.** The staged-codegen idea matters for the design of any DSL the framework grows. Read it; do not link against it.

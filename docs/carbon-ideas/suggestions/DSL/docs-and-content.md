# Docs and Content DSLs

> Documentation is part of a framework's API surface. The choice of authoring DSL determines whether contributors can keep docs in sync with code, whether the reference manual builds reproducibly, and whether end users discover features quickly. The honest answer is "ship MDX for guides, Typst for PDFs, and stop arguing about Markdown flavors."

## MDX
**What it is:** Markdown + JSX — embed live components in docs.
**Superpower:** Component-first docs; interactive examples are first-class. Used by Docusaurus, Astro Starlight, Nextra.
**Where it plugs in:** Default docs format for guides; ship a Starlight or Nextra starter site.
**Maturity:** Stable.
**Home:** https://mdxjs.com

## Typst
**What it is:** Markup-based typesetting with sane syntax + ~0.1s incremental render.
**Superpower:** Real (typed) programming language for content; compiles fast; sane errors. The LaTeX killer.
**Where it plugs in:** Reference manuals, spec PDFs, anything that becomes a printable document. Significantly better DX than LaTeX.
**Maturity:** v0.13+; production-grade.
**Home:** https://typst.app

## Asciidoc(tor)
**What it is:** Markdown-evolved markup with proper semantic features (admonitions, includes, attributes).
**Superpower:** First-class `include::` and conditionals — composable docs that scale beyond a flat MD pile.
**Where it plugs in:** Reference docs that are too large for plain Markdown. The framework's deep API reference, not the getting-started guide.
**Maturity:** Mature.
**Home:** https://asciidoctor.org

## Quarto
**What it is:** Pandoc + computational docs (R/Python/Julia) with versatile output.
**Superpower:** One source → HTML, PDF, Word, slides, books, websites; code chunks executed.
**Where it plugs in:** Data-heavy docs (perf reports, benchmark write-ups). Less so for app-dev guides.
**Maturity:** Stable (Posit).
**Home:** https://quarto.org

## Antora
**What it is:** Multi-repo, versioned AsciiDoc documentation site builder.
**Superpower:** Pulls docs from many repos into one site with a full version matrix.
**Where it plugs in:** When framework docs span core + plugins + examples in separate repos.
**Maturity:** Stable.
**Home:** https://antora.org

## Djot
**What it is:** John MacFarlane's (CommonMark author) successor markup — cleaner than Markdown, simpler than Asciidoc.
**Superpower:** Unambiguous parsing rules; first-class attributes (`{.class}`) and spans.
**Where it plugs in:** "Lighter Asciidoc, better Markdown" candidate for any user-content markup. Small ecosystem.
**Maturity:** Spec stable.
**Home:** https://djot.net

## Pollen
**What it is:** Racket-based publishing system for "book-like" projects.
**Superpower:** Tag functions are real Racket — content + computation unified. *Practical Typography* was built with it.
**Where it plugs in:** Niche — relevant if the framework targets long-form authoring apps and wants a reference design.
**Maturity:** Stable, niche.
**Home:** https://pollenpub.com

## Recommendation for this framework

**MDX + Typst, with Asciidoc as the heavy-reference fallback.** These three cover the realistic doc surfaces:

**MDX powers the marketing site, the getting-started guide, and the cookbook.** Pick **Astro Starlight** as the site framework — it's faster than Docusaurus, the search story is solved, and the component vocabulary (callouts, tabs, cards) is exactly what framework docs need. Nextra is the next-best alternative; both beat hand-rolled. The killer MDX feature for a framework is *live, interactive examples*: a code playground inline in the docs, running real framework code via WASM, is the kind of detail that converts visitors into users. None of the others can do this without leaving the page.

**Typst handles every PDF that matters.** Reference manuals, white papers, RFC-style spec documents, conference handouts. LaTeX is what you do when you've given up; Typst is what you do when you'd like docs to render in 0.1s with real types and useful errors. v0.13+ is genuinely production-grade and the math/typography output is publishable. If the framework ships a printable spec, it should be in Typst.

**Asciidoc earns its keep on the deep reference.** The framework's "complete API reference" volume — modules, types, every IPC command, every config option — outgrows plain MDX once it crosses a few hundred pages. Asciidoc's `include::` system, attribute substitution, and admonition vocabulary keep things composable. **Antora** is the right shell when this reference spans multiple repos (core, plugins, examples) and needs version matrix support.

Skip **Quarto** unless the framework has a heavy data-science angle (charts, computational notebooks). Skip **Pollen** unless you're literally building a long-form-authoring app and want a reference design for embedded Racket-flavored content. **Djot** is intriguing as a Markdown successor but the ecosystem isn't there — keep an eye on it for the project's third-iteration docs revamp.

The honest tradeoff: this is three tools, not one, and contributors will complain. The reason it's three: a starter guide, a printable spec, and a deep reference are three different problems with three different ergonomics. Forcing one tool to do all three is how you get either soggy Markdown for the spec or LaTeX for the marketing site.

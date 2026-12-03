# Candidate Scanner Expectations

These handwritten expectations are a first pass for `fdu-plbz`, based on the scanner
plan’s
[entity model](../../../../docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#entity-model)
and
[tier 1 contract](../../../../docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#tier-1-fixture-goldens).
Every snapshot is **pending production scanner comparison**. No prototype output was
used to choose the expected entities.

| Source | Included scope case | Evidence source |
| --- | --- | --- |
| `python.py` | A named function inside a method; repeated module assignments emit once | Handwritten; stdlib `ast` checks syntax and named class/function declarations |
| `typescript.ts` | Folded overloads, a nested named function, a module arrow and a local arrow exclusion | Handwritten; pinned `oxc-parser@0.95.0` checks syntax, selected AST forms and an astral identifier’s byte position |
| `rust.rs` | A method belongs to its impl, and a nested named function belongs to the method | Handwritten; syntax and formatting checked with rustfmt 1.11.0 from toolchain 1.100.0 |
| `Lean.lean` | A section preserves namespace containment; an example is excluded | Handwritten; syntax reviewed manually |
| `javascript.js` | Regex versus division, nested templates, ASI after `return`, and genuine declarations after masks | Handwritten; pinned Oxc checks syntax, entity kinds, spans and parents, lexical masks and selected hazard AST forms |
| `typescript-hazards.tsx` | Generic arrows versus comparison, `satisfies`, abstract methods, JSX text and attributes | Handwritten; the same pinned Oxc checks as JavaScript |
| `python-hazards.py` | PEP 701 quote reuse, explicit continuation, `match` as a variable and statement, and a definition under `TYPE_CHECKING` | Handwritten; Python 3.12 or newer AST checks syntax, entity kinds, spans and parents; AST strings and tokenizer comments check masks |
| `rust-hazards.rs` | Raw string delimiters, a raw identifier, a `where` clause and nested comments | Handwritten; syntax and formatting checked with the same pinned rustfmt as `rust.rs`; entity and mask interpretation reviewed manually |
| `LeanHazards.lean` | Named notation, an attribute, an apostrophe name, strings and nested comments | Handwritten; syntax, entity and mask interpretation reviewed manually |

The snapshots assert entities and containment only.
Their `id` fields are local labels for parent references, not graph IDs or stable keys.
Each `exclusions` entry locates a source token and explains why it does not start a
separate entity. The two TypeScript overload signatures fold with their implementation
into one function; `overloads: 2` counts signatures, excluding the implementation.
The five hazard sources add 26 entities and 23 fake declaration names.
Every `Fake…` token has an explicit exclusion and lexical context; the verifier rejects
an unlisted fake token.
Genuine declarations after or around the masks prevent a fixture that merely suppresses
all declarations from satisfying the expectations.
Rust and Lean include declaration bait after the inner comment closes; JavaScript
includes bait in both the inner template text and the outer template tail.

Coordinates use raw UTF-8 bytes, LF newlines, half-open `span` offsets, inclusive
1-based `lines`, and `name_at: [1-based line, 0-based byte column]`. Candidate
declaration spans begin at the first declaration token, including modifiers, and end
after the last source token, excluding trailing whitespace.
The folded overload span covers its signatures through its implementation.
The repeated Python assignment uses the first assignment’s span.
These span choices need confirmation when the shared scanner record is frozen.
The Rust raw identifier’s name is `match`, with its name position after `r#`. The Lean
theorem’s span includes its attribute.

Run the stdlib consistency check from the checkout root:

```sh
python3.12 -I -B explorations/code-structure/fixtures/expectations/verify_expectations.py --self-test
```

Add `--oxc-package "$oracle_package_dir"` to use an existing pinned parser installation.
That selected tier fails if Node, the package, its exact version, or its assertions are
unavailable. It installs nothing.
The checker validates UTF-8 spans, line/name coordinates, parent containment and order,
exclusions and the complete nine-case selection.
Python parsing and the AST entity comparison are always checked.
The self-test rejects six consistency errors and two Python AST errors; the optional Oxc
tier rejects two more errors (a fake entity and a wrong lexical context).
The adjacent `verify_oxc.cjs` is only invoked by the selected Oxc tier and can be syntax
checked with `node --check`. No dependencies are installed by either verifier.

Both Rust sources passed a separate formatting and syntax check:

```sh
rustup run 1.100.0 rustfmt --check --edition 2021 \
  explorations/code-structure/fixtures/expectations/rust.rs \
  explorations/code-structure/fixtures/expectations/rust-hazards.rs
```

The verifier does not invoke rustfmt.
Rust has no entity oracle here, and Lean has no executable syntax check.

This is a small seed corpus, not complete tier 1 coverage or an accuracy measurement.
Docs, edges, imports, generated declarations, decorators, remaining entity kinds and
hazards, malformed input, bounds, streaming splits and cross-surface replay remain for
the full fixture suite.
The four scope sources and their snapshots remain unchanged.
These expectations remain exploratory until replayed against production scanners; they
do not qualify scanner accuracy or ship in the product.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->

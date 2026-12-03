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

The snapshots assert entities and containment only.
Their `id` fields are local labels for parent references, not graph IDs or stable keys.
Each `exclusions` entry locates a source token and explains why it does not start a
separate entity. The two TypeScript overload signatures fold with their implementation
into one function; `overloads: 2` counts signatures, excluding the implementation.

Coordinates use raw UTF-8 bytes, LF newlines, half-open `span` offsets, inclusive
1-based `lines`, and `name_at: [1-based line, 0-based byte column]`. Candidate
declaration spans begin at the first declaration token, including modifiers, and end
after the last source token, excluding trailing whitespace.
The folded overload span covers its signatures through its implementation.
The repeated Python assignment uses the first assignment’s span.
These span choices need confirmation when the shared scanner record is frozen.

Run the stdlib consistency check from the checkout root:

```sh
python3 explorations/code-structure/fixtures/expectations/verify_expectations.py --self-test
```

Add `--oxc-package "$oracle_package_dir"` to use an existing pinned parser installation.
That selected tier fails if Node, the package, its exact version, or its assertions are
unavailable. It installs nothing.
The checker validates UTF-8 spans, line/name coordinates, parent containment, exclusions
and the four-case selection, then rejects three damaged snapshots in memory.
Python parsing is always checked.
The Rust fixture also passed `rustup run 1.100.0 rustfmt --check --edition 2021` in a
separate check; the verifier does not invoke it.
Lean syntax has only manual review here.

This is a small seed corpus, not complete tier 1 coverage or an accuracy measurement.
Docs, edges, imports, generated declarations, remaining entity kinds and hazards,
malformed input, bounds, streaming splits and cross-surface replay remain for the full
fixture suite. These files are not wired into `make check` or shipped in the product.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->

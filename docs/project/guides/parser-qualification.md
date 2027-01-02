# Language Parser Qualification Standard and Runbook

Built-in code-structure extractors (`fdu_core::structure::StructureExtractor`) qualify
proportionally to parser risk before a pull request leaves draft status.

## Risk Tiers

- **Tier A — In-tree hand-written parsers (`fdu-lean`, `fdu-c-cpp`, future custom
  scanners):** Mandatory independent compiler or parser oracle verification across 2 to
  4 pinned real-world upstream repositories, release-mode adversarial
  O(N)/memory/nesting probes, permanent unit regression tests per defect, and a
  committed dated evidence record under
  `docs/project/research/evidence/parser-qualification-<lang>-<date>.md`.
- **Tier B — Third-party parser crate visitors (`ruff-python`, `oxc-js-ts`,
  `syn-rust`):** Permanent unit and three-surface regression tests covering parent
  attribution, spans, edges, and fail-closed limits on every change.
  Full multi-repository oracle qualification applies when introducing a new dialect or
  rewriting AST traversal, not for small targeted visitor fixes.

## Reference-Oracle Policy

1. **Independent backend:** The oracle must not be the same parser library `fdu` embeds.
2. **Zero production dependencies:** Reference compilers and comparison parsers never
   enter `fdu-core`’s workspace `Cargo.lock` or shipped wheels.
3. **Pinned external corpora:** Export real upstream repositories at pinned commit SHAs
   outside the checkout so results are reproducible without vendoring corpora.

| Language / Dialects | Built-in Backend | Tier | Independent Reference Oracle | Recommended Pinned Corpora |
| --- | --- | --- | --- | --- |
| C and C++ (14 extensions) | `fdu-c-cpp` | A | `clang`/`clang++ -fsyntax-only -Xclang -ast-dump=json` + `clang -E` active-line filter, plus `tree-sitter-c`/`cpp` CST sweep | `python/cpython`, `facebook/zstd`, `fmtlib/fmt`, `electron/electron` (`shell/`) |
| Lean 4 (`.lean`, `.hlean`) | `fdu-lean` | A | Official `lean` parser / `.ilean` metadata with stratified per-kind sampling | `leanprover-community/mathlib4`, Lean 4 core (`src/Init/`) |
| Python (`.py`, `.pyi`) | `ruff-python` | B | CPython `compile()`, `ast`, and `symtable` | `python/cpython` (`Lib/`), `pydantic/pydantic`, `fdu` (`crates/fdu-py/`) |
| JS/JSX and TS/TSX | `oxc-js-ts` | B | Official `tsc` syntactic `createSourceFile` (or Acorn/Babel) | `microsoft/TypeScript`, `nodejs/node` (`lib/`), `excalidraw/excalidraw` |
| Rust (`.rs`) | `syn-rust` | B | `ra_ap_syntax` or `rustc` AST (`-Z ast-json`) | `fdu`, `rust-lang/rust` (`library/`), `BurntSushi/ripgrep` |

## Required Verification Dimensions

1. **Pre-registered projection scope:** Document exact mappings to `fdu.graph/1`
   `EntityKind`, `RelationKind`, modifiers, and intentional non-goals before running the
   oracle.
2. **Record-level equivalence:** Compare exact
   `(file, language, kind, name, parent, byte_span, name_span, line_span, modifiers)`
   and relationship tuples—never aggregate totals alone—checking `parent < idx`,
   `rel.source < entities.len()`, and lexical span containment.
3. **Fail-closed malformed/EOF contract:** Unterminated comments, strings, raw strings,
   delimiters, conditionals, and truncated declarations return `FileOutcome::ParseError`
   with zero emitted entities/edges (CLI exit `2` unless `--allow-partial`). Invalid
   UTF-8 returns `FileOutcome::Unsupported`.
4. **Ambiguous-extension and dialect-filter accuracy:** Verify shared extensions (such
   as `.h`) in unfiltered and both filtered directions using exact record tuples,
   cold-versus-warm invariance, and explicit fallback rules.
5. **Adversarial complexity and bounds:** Verify linear O(N) scaling in release mode,
   uniform `MAX_NESTING_DEPTH` (256) capping across all delimiters and preprocessor
   stacks, atomic per-file entity/relation/byte caps, and exact LF/CRLF/BOM/line-splice
   spans.
6. **Three-surface parity:** Verify the same fixture across `fdu-core`, the `fdu` CLI
   (including portable `tryscript` goldens), and the built `fdu` Python wheel in JSON
   and JSON Lines.

## Iterative Convergence and Evidence Artifact

Iterate **Pass 1 (baseline) → Pass N (fix and latch)** until achieving **zero panics**,
**zero unattributed real parser bugs** across the reference-compiler suite and
compilable upstream files, and a complete non-goal accounting for all remaining oracle
deltas.

For Tier A extractors (and Tier B dialect/traversal rewrites), commit
`docs/project/research/evidence/parser-qualification-<lang>-<date>.md` recording:

1. `fdu` commit SHA, Rust toolchain, and exact oracle tool versions and compiler flags.
2. Pinned upstream repository URLs, 40-character commit SHAs, and exact reconciled file
   and byte counts.
3. Concise replay instructions (exact `fdu` and compiler commands plus
   AST-to-`fdu.graph/1` projection rules).
4. Before-and-after convergence summary across passes (admission, unreliable files,
   throughput, and categorized discrepancies) plus pre-registered non-goal breakdown.
5. Release-mode adversarial O(N)/peak-RSS, nesting, and fail-closed EOF results.

## Related Documents

- [Graph extraction guide](graph-extraction.md): supported languages, dialects, limits,
  and API usage
- [Design principles](../architecture/fdu-design-principles.md#parsers-qualify-against-independent-oracles-on-real-codebases):
  why independent multi-codebase qualification is an engine invariant
- [Release process](release-process.md): pre-release gate for built-in extractors
- [C and C++ qualification evidence](../research/evidence/parser-qualification-c-cpp-2027-01-01.md):
  completed convergence record for `fdu-c-cpp`

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->

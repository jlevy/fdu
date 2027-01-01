# Scanner Extraction Reference (Superseded)

> **Superseded in fdu 0.8.0:** The pre-0.8.0 prototype scanner candidates under
> `explorations/code-structure/` (including the external Python worker and separate
> per-language prototype harnesses) were retired when the unified, in-process Rust
> code-structure extraction framework shipped in `fdu 0.8.0`.

For current documentation on code-structure graph extraction across all built-in
languages (Python, JavaScript/JSX, TypeScript/TSX, Rust, Lean 4, C, and C++), see:

- [Graph extraction guide](graph-extraction.md): `StructureExtractor`,
  `StructureRegistry`, supported languages and dialects, entity and relation kinds,
  limits, and custom extractors
- [Parser qualification runbook](parser-qualification.md): mandatory multi-codebase
  independent-oracle qualification standard for all built-in parsers
- [Machine-output reference](../../machine-output.md#code-structure-graphs-fdugraph1):
  the `fdu.graph/1` JSON and JSON Lines wire schema
- [Usage guide](../../usage.md#extract-code-structure-graphs): command-line
  `--extract=graph` and `--extract=metadata-graph` usage

The full pre-0.8.0 prototype extraction notes remain archived in git history prior to
`v0.8.0`; for the broader historical design context, see the
[code-structure plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md)
and [scanner acceptance report](../reports/report-2026-12-05-scanner-acceptance.md).

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->

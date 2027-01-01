# Scanner QA Runbook (Superseded)

> **Superseded in fdu 0.8.0:** The pre-0.8.0 prototype QA harnesses under
> `explorations/code-structure/` and removed worker flags
> (`--graph-unit=python-declarations`, `--graph-python-worker`) were retired when the
> unified, in-process Rust `StructureExtractor` framework shipped in `fdu 0.8.0`.

Current verification for code-structure extraction runs directly in the standard
repository test gates (`make check`, `make test`, `make python-check`) together with
[the parser qualification runbook](parser-qualification.md):

- Unit and adversarial parser tests in `crates/fdu-core/src/structure/` (Python,
  JS/JSX/TS/TSX, Rust, Lean 4, C, and C++) and
  `crates/fdu-core/src/graph/graph_structure_export.rs`
- Multi-codebase reference-compiler and standard-parser qualification per
  [the parser qualification runbook](parser-qualification.md)
- CLI contract tests in `crates/fdu/tests/cli_graph_export_contract.rs` (including
  `--no-default-features` refusal checks)
- Python binding tests in `crates/fdu-py/tests/test_prepared_graph.py`

For current architecture, API, and usage documentation, see:

- [Graph extraction guide](graph-extraction.md)
- [Machine-output reference](../../machine-output.md#code-structure-graphs-fdugraph1)
- [Usage guide](../../usage.md#extract-code-structure-graphs)

The full pre-0.8.0 prototype QA notes remain archived in git history prior to `v0.8.0`;
for the broader historical design context, see the
[code-structure plan](../specs/active/plan-2026-11-30-fdu-code-structure-scanners.md)
and [scanner acceptance report](../reports/report-2026-12-05-scanner-acceptance.md).

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->

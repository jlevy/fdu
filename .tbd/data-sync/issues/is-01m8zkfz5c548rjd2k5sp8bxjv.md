---
type: is
id: is-01m8zkfz5c548rjd2k5sp8bxjv
title: Qualify graph file joins, containment and relationship occurrences on the pinned QA projects
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041r0c2sceknnwdtjg9fr7
parent_id: is-01m8x2dmek62mj5pkmafe1yxtb
hold: null
hold_until: null
created_at: 2026-12-04T04:02:43.499Z
updated_at: 2026-12-04T08:52:03.210Z
started_at: 2026-12-04T04:18:53.284Z
---
Use the scanner QA runbook and audited whole-source oracles on FDU/eza, Metabrowser, tbd and Lean Core. Validate original source ownership and in-file parents, import/reference occurrences and resolution evidence separately. Validate schema, capture and request equality, explicit partial outcomes, and JSON/JSONL equivalence. Keep unpublished candidate or diagnostic graph evidence distinct from a full production capture. Record unsupported facets and compare after each landed writer/consumer change.

## Notes

Draft #303 and the QA runbook exercise file ownership and CPython containment on 450 original Python files. Both diagnostic graph encodings pass structural and cross-record checks, with 2,242 exact observed/native records, 7,404 missing, and zero false or wrong parent spans. Oxc records 3,832 independently checked source occurrences on the Metabrowser and tbd corpora. The Rust names and Lean import witnesses support separate source facets. Production shared-capture/report join, edge emission and target resolution are open under the corresponding writer and language work.

---
type: is
id: is-01m8q1w3b40gpyej8z0r9htgzd
title: Structure accuracy harness (tier 3) and speed budget (tier 4)
kind: task
status: open
priority: 2
version: 26
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: null
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8s31xnyv4k0d8tybz9ytyk4
  - type: blocks
    target: is-01m8s31y6bb4y0wg9dhdm4q7x1
  - type: blocks
    target: is-01m8q1v9mm7d15kzg61f3rfs1s
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
child_order_hints:
  - is-01m8ykc588h9rr35hnvgqwtyff
  - is-01m8ykc5py5qfe3eadzp71fzmd
hold: null
hold_until: null
created_at: 2026-11-30T20:20:51.167Z
updated_at: 2026-12-03T18:41:24.701Z
started_at: 2026-12-03T03:22:58.189Z
---
Implement the tier 3 accuracy harness and tier 4 speed budget from the Testing Strategy of the code-structure scanner plan. Fetch pinned corpora separately and keep oracle dependencies outside the engine workspace. Measure independent per-kind and per-facet denominators, use a filesystem-only Python import finder, and generate accuracy labels against the effective scanner and declared analyzer inputs. Include the strict qualifying gates and generated-table drift checks in the plan.

Measure the same requests against the registered baseline, report which scenarios ran, and retain evidence for metadata-only, code-only, warm summarized, and extracted-record paths. Use the plan’s cache reuse and performance acceptance criteria.

---
type: is
id: is-01m90qbxe98q144cr7w0g57mjw
title: Accept the metrics alias through the shared content request
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8z2c18wtmpprtp2gbtz5p54
hold: null
hold_until: null
review: null
created_at: 2026-12-04T14:29:39.400Z
updated_at: 2026-12-04T15:08:31.130Z
started_at: 2026-12-04T14:30:27.380Z
closed_at: 2026-12-04T15:08:31.129Z
close_reason: "Draft #337 8db010b5 passed independent review and the hosted Linux parity rerun, plus all 23 required checks. Metrics and all select the same cache scope and workload across Rust, CLI and Python. Graph interleaving remains tracked under fdu-25n3."
resolution: null
duplicate_of: null
---
Add the approved equivalent metrics spelling in the shared request grammar and expose it through the normal CLI and installed Python vocabularies. Keep the existing ALL bitset and canonical rendered request, implicit views, cache keys and ordinary work unchanged. Test Rust request equality, same normalized JSON across both commands and each surface, and crossing a cache warmed by either spelling. Later graph-selected requests retain separate acceptance.

## Notes

Implemented the shared metrics sole-term alias on codex/content-metrics-analysis-alias over 1cb3f22bc46cb9884cd9b98d9acdcb896370995b. ALL bits and canonical request_label all remain unchanged. CLI help/guide, Python Analysis.METRICS/native vocabulary and portable expected goldens are synchronized. Real core request/render/content identity equality passes. Installed API and console acceptance verifies both spellings cold, default views, relevant exact JSON fields, both cross-surface cache directions and five invalid combinations. Full installed public_smoke.py passes. Core vocabulary tests 2 passed, focused identity test 1 passed, CLI library suite 108 passed, all CLI goldens 275 passed, expanded cross-warm matrix 90 combinations and 47 required cache serves with zero violations. Strict core/CLI/PyO3 Clippy, Ruff, rustfmt, documentation formatting, portability and atomic-write audit pass. Local evidence retained in the metrics-alias validation artifact for parent handoff. Full make check, independent Astra review and hosted CI remain parent-owned before merge. Linux Python parity baseline is intentionally untouched; refresh only from CI deviations-python-linux artifact. After-graph equivalence remains tracked in fdu-25n3. Keep this bead open pending integration gates.

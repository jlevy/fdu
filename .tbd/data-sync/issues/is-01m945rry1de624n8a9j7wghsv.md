---
type: is
id: is-01m945rry1de624n8a9j7wghsv
title: Bind portable Python replay qualification to unchanged Rust receipt bytes
kind: bug
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9413wm3zqg25k5rzc1hhr2c
hold: null
hold_until: null
review: null
created_at: 2026-12-05T22:39:04.128Z
updated_at: 2026-12-05T23:57:29.188Z
started_at: 2026-12-05T22:40:12.898Z
closed_at: 2026-12-05T23:57:29.187Z
close_reason: "Draft #463 aee407adc50cf6bfb5a6acf2e07266f49832c06d validates, hashes and rechecks one bounded retained Rust receipt with the original-file evidence preserved on drift. Full local and exact hosted gates passed, independent A/B/C/D clean, and owner disposition 7447960031 verified."
resolution: null
duplicate_of: null
---
Independent staged tree fe50cd86 review reproduced a benign one-file Git replay where replacing the Rust receipt immediately after validation yielded exact qualification with the replacement malformed receipt hash. Read bounded immutable bytes, validate and hash the same snapshot, check persistent drift before final qualification, and preserve direct rows and incomplete evidence on failure. Add focused controls, repeat the 2,257-original replay, and rerun the full exact gate before draft publication. Raw evidence review-python-supervisor-fe50cd86/receipt-drift.json and receipt_drift.py. Link to the code-structure plan spec when working from the semantic branch.

## Notes

Local repair uses one bounded byte snapshot for validation and hash, then verifies persistent retention before marking complete and preserves failure observations. Fourteen focused tests and 2,257 scoped originals pass with unchanged raw pack/receipts. Independent 1+8 drift cases and two capacity tests at E/review-python-receipt-repair passed. Integrated read-only open uses literal flags to pass repository atomic-write lint. Full exact staged gate, independent confirmation and publication remain pending.

2026-12-05 23:36 UTC. Receipt repair shipped to draft #463 aee407adc50cf6bfb5a6acf2e07266f49832c06d. Exact final tree e3ed2aa854d48311b6909bcc0e98721d8e497989 passed local make check. Fourteen independently rerun tests and eleven positive/drift/failure/capacity controls agree. Keep open until hosted CI, exact published reviews and owner disposition.

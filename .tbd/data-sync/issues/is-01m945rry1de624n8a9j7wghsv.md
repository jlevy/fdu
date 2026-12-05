---
type: is
id: is-01m945rry1de624n8a9j7wghsv
title: Bind portable Python replay qualification to unchanged Rust receipt bytes
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9413wm3zqg25k5rzc1hhr2c
hold: null
hold_until: null
created_at: 2026-12-05T22:39:04.128Z
updated_at: 2026-12-05T22:40:12.899Z
started_at: 2026-12-05T22:40:12.898Z
---
Independent staged tree fe50cd86 review reproduced a benign one-file Git replay where replacing the Rust receipt immediately after validation yielded exact qualification with the replacement malformed receipt hash. Read bounded immutable bytes, validate and hash the same snapshot, check persistent drift before final qualification, and preserve direct rows and incomplete evidence on failure. Add focused controls, repeat the 2,257-original replay, and rerun the full exact gate before draft publication. Raw evidence review-python-supervisor-fe50cd86/receipt-drift.json and receipt_drift.py. Link to the code-structure plan spec when working from the semantic branch.

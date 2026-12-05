---
type: is
id: is-01m93phapqt4jvbaw4c5n18v3a
title: Pin the complete refused-control graph fixture
kind: bug
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m93nj81p8grxckhpwe8cw04d
hold: null
hold_until: null
review: null
created_at: 2026-12-05T18:12:51.542Z
updated_at: 2026-12-05T19:22:58.838Z
started_at: 2026-12-05T18:25:11.125Z
closed_at: 2026-12-05T19:22:58.837Z
close_reason: "Implemented and verified on exact #447 at 0ba089fc, including full local and hosted gates. Lower #420 and #424 landing dependencies remain open in fdu-58td and fdu-cahv."
resolution: null
duplicate_of: null
---
PR #420 Review A1 shows that removing the known 9-byte .gitignore file or changing its size in a consistent report and both graph encodings passes. Pin the complete refused-control fixture inventory, root identity, parent paths and file sizes independently. Replay the exact archived positive and both mutations.

## Notes

Repair published in #447 at 0ba089fc above #446. Exact refused-control fixture now requires the .gitignore and source files with their original sizes and parent topology. Baseline receipt unchanged; missing and wrong-size controls now refuse. Independent review and exact gates running.

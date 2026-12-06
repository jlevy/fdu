---
type: is
id: is-01m92g10vfcp8pchpxgk3bg3sc
title: Resolve Python graph writer gate and per-file root lookup findings
kind: bug
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m92cx6z57ymdzg88ar5kcv4f
child_order_hints:
  - is-01m9695grkwdws723pwzw98dmq
  - is-01m9695j0y3pf9nfnks8ggzc3g
hold: null
hold_until: null
created_at: 2026-12-05T06:59:51.278Z
updated_at: 2026-12-06T18:16:57.627Z
started_at: 2026-12-05T07:00:10.401Z
---
Address #428 Astra A1 filename gate by giving the Rust test file a unique basename. Address dedicated performance D1 by passing existing borrowed inventory entries into the optional writer instead of scanning all roots per file and building a second manifest. Verify 16 reversed roots retain exact file keys and complete declaration counts; collect exact hosted and follow-up reviews.

---
type: is
id: is-01m90jxe5n9nc15jqe7s5j2kh5
title: Prove standalone real-parser source-distribution rebuild
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m90fhdvgy77vkqb3rmh13k9c
hold: null
hold_until: null
created_at: 2026-12-04T13:11:50.708Z
updated_at: 2026-12-04T13:12:13.492Z
started_at: 2026-12-04T13:12:13.491Z
---
Build a nonshipping source-distribution proof at the pinned macOS wheel baseline. Package all real worker Cargo source and locked build inputs, rebuild into fresh dedicated target/build directories without prebuilts or original-checkout access, install the resulting wheel and replay both real parsers. Keep ordinary packaging unchanged. Stage and statically validate first; pace local disk or use an isolated hosted build. Record actual rebuilt inputs and remaining platform or deployment-floor gaps.

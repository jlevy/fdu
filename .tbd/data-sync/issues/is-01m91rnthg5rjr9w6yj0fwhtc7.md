---
type: is
id: is-01m91rnthg5rjr9w6yj0fwhtc7
title: Align bare TypeScript declaration filename initializer admission
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m91mtb4m6y494pvj63et68n9
created_at: 2026-12-05T00:11:47.116Z
updated_at: 2026-12-05T00:11:47.116Z
---
Exact pinned preflight found two differential const initializer controls for the bare .d.ts filename, one direct and one enclosed in a named namespace. Verify dialect classification with the reference readers and Oxc 0.159 against normal named .d.ts, .mts, .cts, and ordinary .ts controls. Preserve the existing rule for admitted initializers.

---
type: is
id: is-01m91rnthg5rjr9w6yj0fwhtc7
title: Align bare TypeScript declaration filename initializer admission
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m91mtb4m6y494pvj63et68n9
hold: null
hold_until: null
review: null
created_at: 2026-12-05T00:11:47.116Z
updated_at: 2026-12-05T01:49:12.172Z
started_at: 2026-12-05T00:39:25.813Z
closed_at: 2026-12-05T01:49:12.171Z
close_reason: "Bare declaration filename controls pass at exact #388 head 672b5c2a with all 23 hosted checks and Astra review. Verified the complete original per-file member arrays in artifact 15908171770."
resolution: null
duplicate_of: null
---
Exact pinned preflight found two differential const initializer controls for the bare .d.ts filename, one direct and one enclosed in a named namespace. Verify dialect classification with the reference readers and Oxc 0.159 against normal named .d.ts, .mts, .cts, and ordinary .ts controls. Preserve the existing rule for admitted initializers.

## Notes

Draft #388 at be846cc9 corrects ambient detection at the point const initializers are admitted. Preserve explicit declare, named declaration extensions, and for-in/of bindings. Reject missing initializers under bare .d.ts/.d.mts/.d.cts according to native syntax. The same 38 tests and 1,647 prior native controls passed, including the original two disagreements. Exact hosted run 47456902409 is pending.

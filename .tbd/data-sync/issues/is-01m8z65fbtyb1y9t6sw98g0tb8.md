---
type: is
id: is-01m8z65fbtyb1y9t6sw98g0tb8
title: Preserve JavaScript-family dialect identity at the optional lexer seam
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8s31xnyv4k0d8tybz9ytyk4
hold: null
hold_until: null
review: null
created_at: 2026-12-04T00:09:48.153Z
updated_at: 2026-12-04T00:30:11.942Z
started_at: 2026-12-04T00:10:21.939Z
closed_at: 2026-12-04T00:30:11.941Z
close_reason: "Draft #286 at 055bf82f passed all 21 CI jobs in run 47234726179 and independent Astra review. Four targeted Rust tests verify explicit dialect identity and preserve counts and classifier fragments. Shared dialect-aware lexing and scanner accuracy stay in fdu-2bdl."
resolution: null
duplicate_of: null
---
Borrow the source path through initial and deferred content classification. Give observing sinks explicit JS, TS, TSX or unknown identity before source bytes. The empty sink performs no extension lookup. Verify complete metric and fragment equality across byte splits. Shared template, regex and JSX handling remains in the language scanner follow-up.

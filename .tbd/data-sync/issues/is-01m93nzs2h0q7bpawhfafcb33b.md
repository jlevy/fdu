---
type: is
id: is-01m93nzs2h0q7bpawhfafcb33b
title: Return structured refusal for unreadable benchmark compression
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92xdp5n6648f8c33xhrhycm
hold: null
hold_until: null
review: null
created_at: 2026-12-05T18:03:16.432Z
updated_at: 2026-12-05T18:40:06.959Z
started_at: 2026-12-05T18:07:06.499Z
closed_at: 2026-12-05T18:40:06.959Z
close_reason: "Scoped replay and review fixes complete in FDU #444 at daf1d7ae. Full local make check and 21 applicable hosted checks passed with two expected skips. Independent E/D approved the exact head, and marked owner dispositions are posted. Controlled timing and broader measurement qualification are tracked separately."
resolution: null
duplicate_of: null
---
Astra #444 Review A2 demonstrated corrupt DEFLATE can escape audit and CLI error handling as zlib.error. Convert the exception to the structured redacted audit refusal and verify with bounded synthetic corrupt retained output.

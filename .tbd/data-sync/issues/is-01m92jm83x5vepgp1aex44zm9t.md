---
type: is
id: is-01m92jm83x5vepgp1aex44zm9t
title: Expose full-retained Python declaration graph export from the installed wheel
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m8x2dmek62mj5pkmafe1yxtb
child_order_hints:
  - is-01m92kyw7vzwfq6x1ycx13ezf4
hold: null
hold_until: null
review: null
created_at: 2026-12-05T07:45:18.460Z
updated_at: 2026-12-05T09:13:55.980Z
started_at: 2026-12-05T08:16:02.983Z
closed_at: 2026-12-05T09:13:55.979Z
close_reason: "Draft #435 at 2ed4a886 passed 23 hosted checks. Astra C verified exact installed native-wheel identity and rejection of incomplete or substituted runtime modules; exact original graph receipts cover both encodings and all three modes."
resolution: null
duplicate_of: null
---
Expose a narrow explicit Python declaration export writer over prepare_capture/write_python_graph, with selected trusted parser, limits and JSON/JSONL output. Own native work outside the GIL, close/save safely, preserve metadata and metrics defaults, and verify same captures, original corpora, refusal and sink early-stop semantics from an installed wheel. Preserve the full-retained projection without accepting report selection arguments it cannot honor. Broad CLI Bulk grammar remains fdu-nfox.

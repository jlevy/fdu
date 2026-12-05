---
type: is
id: is-01m92qt7at8qzx7f3g7r2f72eq
title: "PR #437 A1: independently check CLI graph admission byte charges"
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m92ntt0m7nrwnvcqqxgp4r72
hold: null
hold_until: null
review: null
created_at: 2026-12-05T09:15:57.145Z
updated_at: 2026-12-05T09:16:05.220Z
started_at: 2026-12-05T09:16:00.099Z
closed_at: 2026-12-05T09:16:05.220Z
close_reason: Fixed in 7669657. Both fresh release entry points match complete and capped graph admission charges across all 450 original files. Regression controls reject changed charges and mismatched row-layout witnesses.
resolution: null
duplicate_of: null
---
Astra A Medium at compare_cli_graph_corpus.py check_unit copied the candidate value into the expected summary, accepting changed or omitted charges. Use admitted originals, independent declaration counts, and the Rust layout witness for both encodings. Review https://github.com/jlevy/fdu/pull/437#issuecomment-7435423617.

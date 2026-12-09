---
type: is
id: is-01m944s12g2nqk1hgd4pnffd1r
title: Qualify the explicit compiler-backed core Python declaration provider
kind: task
status: closed
priority: 2
version: 10
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m944s5kgemqbr10a803t5bth
parent_id: is-01m92wz91v7g6vq2kkxfbe5gfp
child_order_hints:
  - is-01m96bs12a3n251v1qf5q2n2zm
hold: null
hold_until: null
review: null
created_at: 2026-12-05T22:21:43.887Z
updated_at: 2026-12-09T00:12:08.842Z
started_at: 2026-12-05T22:21:44.801Z
closed_at: 2026-12-09T00:12:08.842Z
close_reason: "Delivered and verified on Stack #458 in ready PR #464 (a3b7f7264, 23/23 CI green, Reviews A/B/C/D) and PR #468 (e3973d0d6); both blockers (fdu-oxvc, fdu-omlb) and downstream fdu-by43 (#477) closed."
resolution: null
duplicate_of: null
---
Add and qualify an explicit core provider that first applies pinned CPython compile-only admission, then extracts native Ruff declarations on the same borrowed verified source. Preserve a distinct producer identity, no fallback or implicit runtime discovery, total per-file wait, bounded framing and restart, no partial facts on rejection, zero-record files, and ordinary-provider behavior. Test exact Rust capture and graph writer coverage including non-text, source refusal and operational unavailability. Leave public default selection and every machine schema unchanged.

## Notes

Independent P3 review db059e20713eb38dd8a06150d08b1c2436cc60b44c15058b8d38edbb24d5e762 clean on exact staged 9b76d592. 27 compiled tests, traced 9 compiler requests/3 refusals/6 Ruff dispatches, both wire encodings and four failure paths; exact original bytes. Combined P2/P3 preflight has only a plan paragraph conflict with prepared resolution; prospective P3 957eae2d and P4 d08d94e4 (p3-p4-forward-preflight.json). Live merge-forward and full gates remain.

2026-12-05 23:36 UTC. Merged forward onto verified draft #463. Actual staged tree 957eae2d9e32e3e82ba81f2a66c0ba77140a67e7 equals the preflight, with four reviewed source blobs unchanged. Full external make check queued after #462 retry. See E/python-composite-provider/exact-957eae2d-make-check.*.

2026-12-06: #464 is open and ready at a3b7f726437feacbf5fcd863d6c883a19654568f over #463, exact local make check exit 0 and 25 guided stack anchors verified. Independent B/C clear, and senior A carried forward across identical four Rust blobs. Dedicated performance D1 is tracked as fdu-omlb; tests reproduce extra compiler launch/dispatch after terminal declaration failure. Exact hosted and integrated release performance gates remain.

Exact #464 standard CI 47688290936 and native workflow 47688291201 both succeeded, 23 checks passed. Both checkouts used synthetic commit 5641edcc3dad87e9ec5354881b200ccaa269415c with tree 957eae2d9e32e3e82ba81f2a66c0ba77140a67e7, byte-identical to the reviewed head. Native log explicitly executes compiled_provider_qualifies_the_same_verified_bytes_before_graph_emission and reports ok. The independent exhaustion fix fdu-omlb and broader installed/controlled performance work remain associated.

---
type: is
id: is-01m91jww1b766j13qrj0cn07mx
title: Qualify authored Python base targets independently of runtime import availability
kind: task
status: closed
priority: 1
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9175v31y4931a3apfs975m5
hold: null
hold_until: null
review: null
created_at: 2026-12-04T22:30:46.569Z
updated_at: 2026-12-04T23:54:20.605Z
started_at: 2026-12-04T22:43:43.518Z
closed_at: 2026-12-04T23:54:20.604Z
close_reason: "Draft #382 exact head c61e51ce passed 23 hosted checks and two Astra reviews. Native capture and CPython agree on all 502 original bases and 22 written target identities in run 47444409152 artifact 15900815096."
resolution: null
duplicate_of: null
---
Reconcile all 22 original imported-base candidates against the qualified retained module graph and separately prove the authored source declaration. Require a matching qualified module and captured source key, a unique direct written class anchor, and independently checked local binding without competing writes, deletion, wildcard imports or opaque reexports. Keep known SCC membership and incomplete coverage on their existing validity boundary. Use explicit link, missing, ambiguous and incomplete outcomes. Run same-source CPython entry-order and decorator-substitution controls without claiming runtime import availability. Review the relation semantics and wire identity before public exposure.

## Notes

Draft #382 (6982d5e9) emits private authored target identities from the same immutable capture, including original alias match, target module and file key, direct class byte start, and primary graph vertex indices. CPython 3.12.13 independently attributed all 502 bases across 273 files, with 22 exact preflight targets. Nine held-out groups check alias, file and graph identity and complete receipts. Runtime availability remains unassessed. Exact native and senior review gates are pending.

Final stacked head c61e51ce carries only TypeScript changes from independently reviewed 50add721. The complete scoped Python blob diff is identical. A checked all original rows and class anchors; B rejected 691 malformed receipts and passed nine focused tests. Prior Linux arm64 1,404-test suite passed including the new Rust alias witness. Exact hosted captured targets await native workflow 47444409152 and CI 47444409162.

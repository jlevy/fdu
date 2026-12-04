---
type: is
id: is-01m91jww1b766j13qrj0cn07mx
title: Qualify authored Python base targets independently of runtime import availability
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9175v31y4931a3apfs975m5
hold: null
hold_until: null
created_at: 2026-12-04T22:30:46.569Z
updated_at: 2026-12-04T22:43:43.520Z
started_at: 2026-12-04T22:43:43.518Z
---
Reconcile all 22 original imported-base candidates against the qualified retained module graph and separately prove the authored source declaration. Require a matching qualified module and captured source key, a unique direct written class anchor, and independently checked local binding without competing writes, deletion, wildcard imports or opaque reexports. Keep known SCC membership and incomplete coverage on their existing validity boundary. Use explicit link, missing, ambiguous and incomplete outcomes. Run same-source CPython entry-order and decorator-substitution controls without claiming runtime import availability. Review the relation semantics and wire identity before public exposure.

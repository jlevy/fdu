---
type: is
id: is-01m93wanf8vrkh4semc5wxjjd5
title: "PR #284 A1: Share the Python layout grouping bound across formatted fields"
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m8yy71s6mk0ptdf61wqky5f5
hold: null
hold_until: null
review: null
created_at: 2026-12-05T19:54:04.646Z
updated_at: 2026-12-05T19:54:28.403Z
started_at: 2026-12-05T19:54:22.508Z
closed_at: 2026-12-05T19:54:28.401Z
close_reason: "Fixed at ef1bf22a, verified by independent B and exact hosted CI. Marked disposition: https://github.com/jlevy/fdu/pull/284#issuecomment-7444369459"
resolution: null
duplicate_of: null
---
Historical reviewer A found f-string replacement operators could bypass the Python layout grouping budget. Exact Astra B at ef1bf22adc264fb8764fbf9973a8b05d874a37d6 verifies the typed 200-level budget across ordinary and formatted-field delimiters with six CPython 3.12.13 boundary controls. Review A: https://github.com/jlevy/fdu/pull/284#issuecomment-7396556347. Review B: https://github.com/jlevy/fdu/pull/284#issuecomment-7396630707.

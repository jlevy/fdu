---
type: is
id: is-01m93wanx5fk7vmepdzctrrjqz
title: "PR #284 A2: Verify Python token and layout events in one stream"
kind: bug
status: closed
priority: 3
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m8yy71s6mk0ptdf61wqky5f5
hold: null
hold_until: null
review: null
created_at: 2026-12-05T19:54:05.092Z
updated_at: 2026-12-05T19:54:28.417Z
started_at: 2026-12-05T19:54:22.537Z
closed_at: 2026-12-05T19:54:28.417Z
close_reason: "Fixed at ef1bf22a, verified by independent B and exact hosted CI. Marked disposition: https://github.com/jlevy/fdu/pull/284#issuecomment-7444369459"
resolution: null
duplicate_of: null
---
Historical reviewer A requested combined token parity and event order across CRLF, multiline literals, f-string fields and indentation. Exact Astra B verifies the mixed-stream regression at ef1bf22adc264fb8764fbf9973a8b05d874a37d6. Review A: https://github.com/jlevy/fdu/pull/284#issuecomment-7396556347. Review B: https://github.com/jlevy/fdu/pull/284#issuecomment-7396630707.

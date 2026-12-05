---
type: is
id: is-01m93wkc6s0pm01s4s7tje8hv1
title: "PR #377 A1: Inherit the enclosing ambient state inside decorators"
kind: bug
status: closed
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m91g2xghb38dtr8jnk5rmkx4
hold: null
hold_until: null
review: null
created_at: 2026-12-05T19:58:50.071Z
updated_at: 2026-12-05T20:00:02.790Z
started_at: 2026-12-05T19:59:56.084Z
closed_at: 2026-12-05T20:00:02.790Z
close_reason: "Verified exact #377 by Astra C and hosted native corpus. Marked dispositions: https://github.com/jlevy/fdu/pull/377#issuecomment-7444444070 https://github.com/jlevy/fdu/pull/377#issuecomment-7444444367"
resolution: null
duplicate_of: null
---
A decorator on its own declared class or property evaluates with the enclosing ambient state. The original gate falsely refused using in valid decorator callbacks. Exact Astra C on 644b0f58 verifies the repair from a76e712e, holding inherited ambient refusals and full emitted records. See https://github.com/jlevy/fdu/pull/377#issuecomment-7444362231.

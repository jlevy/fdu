---
type: is
id: is-01m943y2dwbt1bj9m8r6sj86s7
title: Reject legacy octal escapes in quoted TypeScript generator constructor keys
kind: bug
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m931qnkjp4fnk790y9p2mgnt
hold: null
hold_until: null
review: null
created_at: 2026-12-05T22:07:00.539Z
updated_at: 2026-12-09T00:12:08.228Z
started_at: 2026-12-05T22:11:52.884Z
closed_at: 2026-12-09T00:12:08.228Z
close_reason: "Delivered and verified on Stack #458 in ready PR #462 (f3f102722, Reviews A/B/C, 23/23 CI green, local gate exit 0 after fdu-wpqb closed)."
resolution: null
duplicate_of: null
---
Exact #459 independent review found a quoted generator key whose SWC decoded value is constructor can contain a legacy octal escape that TypeScript 5.9.3 syntactic diagnostics refuse. Both compiler-profile projections emitted facts on four ordinary and async .ts/.tsx reproductions. Keep exact witnessed original byte ranges and reject numeric string escapes only at that decoded generator key. Preserve actual valid identifier, identity, hex, Unicode, doubled-backslash and line-continuation controls, strict SWC and unrelated error refusals. Candidate branch codex/typescript-generator-constructor-escapes above #461.

## Notes

Scoped #462 draft f3f10272 independently A/B/C verified 84 matching refusals plus 154 positives, 622/409 originals, two exact hosted workflows passed. Original #459 A1 has exact owner deferred-to-successor 7447287317. Full local #462 exit 2 on two unrelated-appearing Python worker deadlines is under fdu-wpqb with retry queued, so leave readiness/delivery open.

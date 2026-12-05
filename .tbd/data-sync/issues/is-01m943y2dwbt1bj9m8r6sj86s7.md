---
type: is
id: is-01m943y2dwbt1bj9m8r6sj86s7
title: Reject legacy octal escapes in quoted TypeScript generator constructor keys
kind: bug
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m931qnkjp4fnk790y9p2mgnt
hold: null
hold_until: null
created_at: 2026-12-05T22:07:00.539Z
updated_at: 2026-12-05T22:11:57.192Z
started_at: 2026-12-05T22:11:52.884Z
---
Exact #459 independent review found a quoted generator key whose SWC decoded value is constructor can contain a legacy octal escape that TypeScript 5.9.3 syntactic diagnostics refuse. Both compiler-profile projections emitted facts on four ordinary and async .ts/.tsx reproductions. Keep exact witnessed original byte ranges and reject numeric string escapes only at that decoded generator key. Preserve actual valid identifier, identity, hex, Unicode, doubled-backslash and line-continuation controls, strict SWC and unrelated error refusals. Candidate branch codex/typescript-generator-constructor-escapes above #461.

## Notes

Candidate on #461 c18846db rejects numeric escapes only in retained generator string keys decoded as constructor; exact key/digest and compiler proof unchanged. Independently authored 238-case replay now agrees on all 84 refused sources in both profiles and preserves all 154 exact valid positives. 68 native tests passed. Inherited nonconstructor escape gap has separate tracked scope. Hosted review/delivery and original corpora replay remain open.

---
type: is
id: is-01m8yhpphyndr05qr5gqhsapzm
title: Preserve Python lexical context in same-quote f-string fields
kind: bug
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8yffqk35b52fx94drgjgccw
parent_id: is-01m8yffqk35b52fx94drgjgccw
hold: null
hold_until: null
created_at: 2026-12-03T18:12:12.477Z
updated_at: 2026-12-03T18:13:43.498Z
started_at: 2026-12-03T18:13:43.498Z
---
CPython 3.12.13 accepts this four-line Python source and parses an assignment to a formatted string whose replacement field is one triple-quoted constant. The hash and declaration-looking text are inside the constant.

```python
value = f"""{"""first
# literal content
def apparent(): pass
"""}"""
```

Published FDU 0.7.0 and the tested semantic stack at ba3fd2838 both report 3 code lines and 1 comment line. The existing code-line convention counts nonblank literal contents as code here. The same-quote triple opener is reaching the ordinary quote state, so the counter can misclassify literal contents and the eventual scanner can mistake them for declarations.

Fix the shared Python lexical classification. Pin the reproducer, include a genuine comment inside a replacement expression as a negative control, and check count-only and observed results at every split. Cover nested fields, adjacent literals, original spans and bounded recovery. Record any resulting code analyzer identity decision with the cache evidence. Do not infer a generic Python lexer or complete entity scanner from these cases. The scanner-facing event acceptance remains fdu-og5l and depends on trustworthy contexts for this fixture.

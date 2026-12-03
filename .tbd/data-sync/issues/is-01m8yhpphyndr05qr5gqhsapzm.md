---
type: is
id: is-01m8yhpphyndr05qr5gqhsapzm
title: Preserve Python lexical context in same-quote f-string fields
kind: bug
status: closed
priority: 2
version: 10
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
review: null
created_at: 2026-12-03T18:12:12.477Z
updated_at: 2026-12-03T19:50:36.862Z
started_at: 2026-12-03T18:13:43.498Z
closed_at: 2026-12-03T19:50:36.861Z
close_reason: "Corrected the repository self-check and verified it on the reviewed #273 commit and integrated stack. All 21 hosted CI jobs passed on the corrected #273."
resolution: null
duplicate_of: null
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

## Notes

Draft #273 at 3c0778db has the bounded Python mode stack and the analyzer version-5 update. Default and no-default focused suites each passed 25 tests. The version identity and isolated unit invalidation tests passed. Astra had no actionable findings on the pinned head. Real CLI migration, standard goldens, hosted CI, and measured performance remain separate evidence. https://github.com/jlevy/fdu/pull/273#issuecomment-7388583688

Follow-up: Exact head 1d88814a4cec916678c0cfdb3573079e5df41ab3 passed 21 hosted CI jobs and local all-target all-build-features core Clippy. Independent Astra review found no actionable issues on that head. The code-equivalent functional build passed all 275 CLI golden cases and matched CPython 3.12.13 on physical, code, comment and blank counts in nine targeted source files. The original witness is four code lines and zero comment lines. A real v4-to-v5 migration refreshed code records while line and word record-set bytes stayed identical. Its response matched warm and cache-off responses. Full production scanner-event replay and performance qualification stay tracked by fdu-og5l and fdu-fsan.
https://github.com/jlevy/fdu/actions/runs/47178256784
https://github.com/jlevy/fdu/pull/273#issuecomment-7388818846

Reopened: The full local handoff gate found a stale code analyzer version in content-selfcheck.

The full local run initially found a stale version-4 assertion in the repository self-check. The only change from the prior reviewed #273 head updates that assertion. On a9fe252ed6607dd5a9557d60df03640eaa746d54, make content-selfcheck passed on 1,310 tracked files, all 21 hosted CI jobs succeeded, and Astra confirmed the assertion matches production. On the integrated 9a1e8795 tip, the same self-check, all 275 CLI goldens, and the Rust core test suite passed. This closes the f-string correctness fix; production scanner events remain tracked in fdu-og5l.
https://github.com/jlevy/fdu/actions/runs/47185514241
https://github.com/jlevy/fdu/pull/273#issuecomment-7389829627

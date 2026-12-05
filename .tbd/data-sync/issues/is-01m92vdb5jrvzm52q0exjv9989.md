---
type: is
id: is-01m92vdb5jrvzm52q0exjv9989
title: Honor generator annotation scopes in written Python alias validation
kind: bug
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92rwkq53srwzvpnt8t5azst
hold: null
hold_until: null
review: null
created_at: 2026-12-05T10:18:49.393Z
updated_at: 2026-12-05T11:06:09.352Z
started_at: 2026-12-05T10:23:34.956Z
closed_at: 2026-12-05T11:06:09.351Z
close_reason: "CPython generator-scope regression fixed at 2ca99b15. Full clean-head make check passed on external APFS, exact hosted CI 23 successes and two expected skips, original 454-file and 487-control evidence retained, independent Review C approved, and Review B owner disposition posted on draft #439."
resolution: null
duplicate_of: null
---
PR #439 Review B1 at ca112847. Match pinned CPython admission for await in generator body, filters and later iterables in alias RHS, bounds and constraints. The first iterable inherits the outer scope. Retain rejection of walrus and yield where required and cover nested scopes. https://github.com/jlevy/fdu/pull/439#issuecomment-7436346921

## Notes

B1 corrected in local fix commit 2ca99b15383df4260e3a321221a6a251e09b01da. Only the written-alias annotation visitor and paired control script changed. Generator first iterables inherit the outer await permission; filters, later iterables and the element use inner permission, restored after nested generators. Await operands are visited; yield, yield-from, walrus and lambda-body/default boundaries are retained.

Red-first evidence: the retained ca112847 executable refused a valid generator-await alias and the preceding Good alias; corrected tests pass 84 paired CPython 3.12.13/native controls across RHS, bounds and constraints. The exact 487-source matrix now has 235 exact, 162 matched refusals and 90 unchanged compiler gaps: all 25 over-refusals changed to exact, with no other status changes. All 450 primary originals/190 aliases and four CPython originals/37 aliases/27 owned aliases remain exact. The full CPython Lib audit retains 1787 exact files, 12 matched refusals and eight future-statement disagreements across 1807 originals, and remains unqualified.

Native Python 20 tests, clippy -D warnings, rustfmt, Ruff format/check, legacy type-parameter controls (five originals/118 records), legacy signatures and make docs-format passed. Full make check exited 0 at the clean fix head. Initial HFS filename-normalization failure is preserved; the same filename fixture and full gate pass using the task's existing ext3-backed APFS TMPDIR, with dedicated external target/caches.

Final receipt and all logs are retained in external evidence python-written-type-aliases/2ca99b15383df4260e3a321221a6a251e09b01da/. Executable SHA256: b4962e6dbe43eadce14b134445ed23a31281a1aa54c3302b4de94886bb503d25. No push or GitHub mutation was performed by this addressing agent. Closing and disposition publication remain with the coordinator; unrelated compiler-admission work was not edited.

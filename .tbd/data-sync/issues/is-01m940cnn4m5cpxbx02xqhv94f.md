---
type: is
id: is-01m940cnn4m5cpxbx02xqhv94f
title: Preserve returned Python reference errors in compiler QA
kind: bug
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m944s6fjeennjcrxs14gcynw
parent_id: is-01m93ywgrv7tvt1px4ae30xfn0
hold: null
hold_until: null
review: null
created_at: 2026-12-05T21:05:04.675Z
updated_at: 2026-12-09T00:12:07.695Z
started_at: 2026-12-05T22:04:30.960Z
closed_at: 2026-12-09T00:12:07.695Z
close_reason: "Resolved on Stack #458 in ready PR #461 (c18846db6, exact-head Reviews A & B, 23/23 CI green); unblocks fdu-scty."
resolution: null
duplicate_of: null
---
Independent #454 follow-up at b1d153f1 found that the declaration reference returns a projection or AST RecursionError instead of raising. The combined audit can hide it behind a compiler refusal or classify it as a projection mismatch. Preserve the raw reference failure and mark combined unavailable regardless of compiler outcome. Two real compiler control variants now pass locally, along with eight focused tests. Evidence review-454-astra/followup-b1d153f1 and python-compiler-admission-qa. Keep current exact PR pins until review publication.

## Notes

Draft #461 c18846db6a98cbd19c993643ec3df099b6f6cd63 over #460 carries the Review E1 follow-up from #454. Projection assertion, index and iterator errors remain independently unavailable after accepted or refused compilation; explicit NonUtf8 and ordinary AST/tokenization refusals retain old semantics. Three red cases, nine passing controls, independent local review and all six registered reports/4,514 original observations byte-identical. #454 C1/E1 stay deferred until scoped delivery. Wait for exact #461 local/hosted and review follow-up.

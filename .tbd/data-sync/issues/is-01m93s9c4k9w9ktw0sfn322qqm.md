---
type: is
id: is-01m93s9c4k9w9ktw0sfn322qqm
title: Terminate and reap timed-out native benchmark workers
kind: bug
status: closed
priority: 1
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
hold: null
hold_until: null
review: null
created_at: 2026-12-05T19:00:56.593Z
updated_at: 2026-12-05T20:14:03.457Z
started_at: 2026-12-05T19:06:07.553Z
closed_at: 2026-12-05T20:14:03.456Z
close_reason: "Exact #449 a20c2abd passed the full local gate, both hosted workflows and four exact independent reviews. Lower D1 disposition https://github.com/jlevy/fdu/pull/374#issuecomment-7444643613, open delivery fdu-a9f3."
resolution: null
duplicate_of: null
---
Independent #374 performance review D1 reproduced that NativeWorker.project and close time out after sending SIGTERM, yet a non-cooperative worker can still be live. It can interfere with later benchmark arms after an invalid sample. Add bounded cleanup, escalate an unresponsive owned child to forced termination, await exit, and make repeated cleanup safe. Test both cooperative and non-cooperative workers, failed requests, and successful measurement behavior. Keep archived successful evidence separate and do not mark lower #374 ready before the finding is explicitly dispositioned.

## Notes

Verified reproduction #374 D1 and published #449 at a20c2abdfc69174557ae41e6eb3c02f3ba705547. Independent senior A, performance B, correctness C and security D approved the exact pin with no findings. Authored lifecycle checks and independent forced-exit/error/accounting tests passed. CI passed; native corpus and a distinct local make check remain to verify. Lower #374 stays draft pending a marked delivery disposition. Ext3 evidence: benchmark-worker-bounded-cleanup and review-449-astra.

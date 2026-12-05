---
type: is
id: is-01m93s9c4k9w9ktw0sfn322qqm
title: Terminate and reap timed-out native benchmark workers
kind: bug
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
hold: null
hold_until: null
created_at: 2026-12-05T19:00:56.593Z
updated_at: 2026-12-05T19:24:14.710Z
started_at: 2026-12-05T19:06:07.553Z
---
Independent #374 performance review D1 reproduced that NativeWorker.project and close time out after sending SIGTERM, yet a non-cooperative worker can still be live. It can interfere with later benchmark arms after an invalid sample. Add bounded cleanup, escalate an unresponsive owned child to forced termination, await exit, and make repeated cleanup safe. Test both cooperative and non-cooperative workers, failed requests, and successful measurement behavior. Keep archived successful evidence separate and do not mark lower #374 ready before the finding is explicitly dispositioned.

## Notes

Verified reproduction #374 D1 and published scoped successor #449 at a20c2abdfc69174557ae41e6eb3c02f3ba705547. Pinned Node lifecycle controls, workflow policy tests and independent C correctness and D security passed. Archived D1 control now reaps the non-cooperative child. Senior/performance and full hosted/local gates remain separate. Lower #374 should not land independently without the correction. Evidence in benchmark-worker-bounded-cleanup on ext3.

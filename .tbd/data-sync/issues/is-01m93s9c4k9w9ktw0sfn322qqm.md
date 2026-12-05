---
type: is
id: is-01m93s9c4k9w9ktw0sfn322qqm
title: Terminate and reap timed-out native benchmark workers
kind: bug
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
hold: null
hold_until: null
created_at: 2026-12-05T19:00:56.593Z
updated_at: 2026-12-05T19:06:13.156Z
started_at: 2026-12-05T19:06:07.553Z
---
Independent #374 performance review D1 reproduced that NativeWorker.project and close time out after sending SIGTERM, yet a non-cooperative worker can still be live. It can interfere with later benchmark arms after an invalid sample. Add bounded cleanup, escalate an unresponsive owned child to forced termination, await exit, and make repeated cleanup safe. Test both cooperative and non-cooperative workers, failed requests, and successful measurement behavior. Keep archived successful evidence separate and do not mark lower #374 ready before the finding is explicitly dispositioned.

## Notes

Astra performance Review D1 is published at https://github.com/jlevy/fdu/pull/374#issuecomment-7443688413 on exact #374 head 5befaca8. Positive and refusal controls are in review-374-astra/performance. A dedicated writer is implementing bounded termination and reaping in a separate worktree. Before further claim-grade runs, complete exact reviews and test noncooperative and normal worker paths, preserve the original error, and establish the lower-layer disposition.

---
type: is
id: is-01m96gksk09wxmmxc1zm773f7c
title: "Wait briefly for worker teardown before polling return_code on pipe EOF (PR #312 D1)"
kind: bug
status: closed
priority: 3
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m90b4m10ygr27d3b4vjab2jg
review: null
created_at: 2026-12-06T20:27:04.157Z
updated_at: 2026-12-07T03:18:51.898Z
closed_at: 2026-12-07T03:18:51.898Z
close_reason: "Resolved and verified in PR #474 (c4ccc8c6 on Stack #458): supervise-worker.py close(wait_seconds=0.1) closes stdin, waits briefly on pipe EOF before kill()/wait() to preserve crash signal/exit codes, and kills/reaps in finally on interrupt. Round-2 review D approved; 23/23 hosted CI checks passed."
resolution: null
duplicate_of: null
---
PR #312 Review D (correctness, https://github.com/jlevy/fdu/pull/312#issuecomment-7464298979) reproduced a waitpid(WNOHANG) teardown race in explorations/code-structure/native-frontends/supervise-worker.py:168 (still present at stack tip 6cf13f7fb): after a worker crashes (e.g. SIGSEGV), stdout closes before child teardown completes, so self.process.poll() intermittently returns None (1/40 macOS SIGSEGV trials) before self.close() sends SIGKILL and drops the true signal/exit code. Fix: close stdin and wait briefly (self.process.wait(timeout=0.1), catching TimeoutExpired) before kill()/wait() and record returncode. Track forward fix on Stack #458.

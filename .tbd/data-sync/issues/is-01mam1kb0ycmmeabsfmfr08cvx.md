---
type: is
id: is-01mam1kb0ycmmeabsfmfr08cvx
title: "Phase 1.1: Fix Python security/correctness blockers, Ruff & BasedPyright errors in code-viz-atlas"
kind: bug
status: closed
priority: 1
version: 4
delegate: antigravity-c080debd@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01mam1ke6c0hqse10rd0ytfmw8
parent_id: is-01mam1kac6s4m4d1ra2cba6nwd
hold: null
hold_until: null
review: null
created_at: 2026-12-24T12:49:44.477Z
updated_at: 2026-12-24T17:32:16.462Z
started_at: 2026-12-24T12:49:48.513Z
closed_at: 2026-12-24T17:32:16.462Z
close_reason: "Completed Phase 1 hardening on Draft PR #513 (Stack #508, commit 058aae526): 0 Ruff errors, 0 BasedPyright errors/warnings, 49/49 Node tests, 24/24 Python tests, Linux LC_ALL=C surrogateescape recovery, Dark WCAG contrast, Reader/playback sync, docs sync, and make code-viz-check wired into CI (21/21 green)."
resolution: null
duplicate_of: null
---
Fix B1 (scrub GIT_DIR in prod+test git env), B2 (fix vacuous path-traversal fixture schema + positive control), B3 (explicit encoding=utf-8 on write_text_atomic + LC_ALL=C test), B4 (empty repo n=0 Tarjan guard), H1 (core.quotepath=false, Popen try/finally + timeout, monotonic monthly snapshots, merge touches), H2 (os.walk onerror + followlinks=False), H3 (root-dir posixpath.join imports, multi-target relative imports, comment-stripped Rust scan), H5 (mtime=0 deterministic gzip, exact-once token guard, parser.error, tomllib Cargo, sys.stdlib_module_names, trailing newline), M1/M2 (58 Ruff errors, 8/8 format, 43 BasedPyright errors, test Node runner timeout, .gitignore __pycache__).

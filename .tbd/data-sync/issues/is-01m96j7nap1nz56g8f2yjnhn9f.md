---
type: is
id: is-01m96j7nap1nz56g8f2yjnhn9f
title: "Reject trailing-separator/dot graph output paths and draw per-call staging entropy (PR #434 G1/G2)"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
review: null
created_at: 2026-12-06T20:55:23.720Z
updated_at: 2026-12-07T02:39:50.088Z
closed_at: 2026-12-07T02:39:50.088Z
close_reason: "Resolved and verified in PR #470 (e7c20b2f on Stack #458): rejected directory-syntax output paths before std::path::absolute and replaced process-wide TEMP_FILE_ENTROPY with per-attempt OS-seeded RandomState entropy. Round-2 independent review C approved (#issuecomment-7469397572); 23/23 hosted CI checks passed including Windows/macOS/Ubuntu and Native frontend corpus."
resolution: null
duplicate_of: null
---
PR #434 Review G (security, https://github.com/jlevy/fdu/pull/434#issuecomment-7464740368), surviving unmodified at stack tip b484a258e (and not covered by queued candidate-short-alias.patch): (1) G1 (Medium, crates/fdu-core/src/snapshot.rs:1229-1238): std::path::absolute strips trailing /. so nonexistent/. publishes a regular file at nonexistent (reproduced on macOS), and trailing / on dangling_symlink/ bypasses pre-staging existence refusal and runs full PythonSourceProvider before failing at hard_link. Reject raw trailing / or \ or final . / .. component with InvalidInput before std::path::absolute. (2) G2 (Low, snapshot.rs:183-186,1240,1418-1441): draw fresh per-call OS-seeded entropy via RandomState::new().build_hasher().finish() while keeping NEXT_TEMP_FILE. Forward fix lands on Stack #458.

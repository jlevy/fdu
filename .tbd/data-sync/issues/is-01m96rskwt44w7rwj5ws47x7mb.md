---
type: is
id: is-01m96rskwt44w7rwj5ws47x7mb
title: "Validate state roots before spawning PendingSave, clear staged capture on analyze_file entry, and offload PreparedCapture drop (PR #413 B1/C1, #308 B1)"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
review: null
created_at: 2026-12-06T22:50:03.544Z
updated_at: 2026-12-07T03:52:59.227Z
closed_at: 2026-12-07T03:52:59.227Z
close_reason: "Resolved and verified in PR #472 (1d065f03 on Stack #458): validated state root inside run_roots before spawning PendingSave, offloaded PreparedCapture index drop via release_indexes after joining PendingSave, and cleared capture.staged on analyze_file entry. Independent Reviews A, B, C, and D approved with 0 remaining findings; 23/23 hosted CI checks passed including Windows, macOS, Ubuntu, and Native frontend corpus."
resolution: null
duplicate_of: null
---
Tracked from dedicated P1 shipped-runtime specialist reviews surviving at stack tip b484a258e: (1) PR #413 Review B (correctness, https://github.com/jlevy/fdu/pull/413#issuecomment-7466397067) B1 (Medium, execution.rs:1120-1123,1165,1204): prepare_capture/prepare_roots_internal call run_roots (spawning PendingSave writes) before validate_state_roots; validate run.state.root() == root.path inside run_roots before spawning or enqueuing run.save. (2) PR #308 Review B (correctness, https://github.com/jlevy/fdu/pull/308#issuecomment-7466396004) B1 (Low, content_analysis.rs:665,683): clear *capture.staged = None at entry to analyze_file as well as analyze_open_file. (3) PR #413 Review C (performance, https://github.com/jlevy/fdu/pull/413#issuecomment-7466404386) C1 (Low, execution.rs:1036): offload PreparedCapture Vec<Arc<Index>> drop via crate::release_indexes. Forward fix lands on Stack #458.

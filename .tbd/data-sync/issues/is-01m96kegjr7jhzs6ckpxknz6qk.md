---
type: is
id: is-01m96kegjr7jhzs6ckpxknz6qk
title: "Harden atomic_write os.link follow_symlinks=False, disjoint observation dirs, and rollback FileNotFoundError (PR #441 G1/G2/H1)"
kind: bug
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
review: null
created_at: 2026-12-06T21:16:36.821Z
updated_at: 2026-12-07T03:18:50.721Z
closed_at: 2026-12-07T03:18:50.721Z
close_reason: "Resolved and verified in PR #474 (c4ccc8c6 on Stack #458): passed follow_symlinks=False to os.link in both atomic_write.py copies, required os.link/os.stat in os.supports_follow_symlinks, enforced disjoint --observations-dir from both --output-dir and --baseline-output in compare_tools.py, and suppressed FileNotFoundError during ObservationStore.seal() rollback. Round-2 review D approved (#issuecomment-7469398601); 23/23 hosted CI checks passed."
resolution: null
duplicate_of: null
---
Tracked from PR #441 Reviews G (security, https://github.com/jlevy/fdu/pull/441#issuecomment-7465022455) and H (correctness, https://github.com/jlevy/fdu/pull/441#issuecomment-7465022804), surviving at stack tip b484a258e: G1 (Low) pass follow_symlinks=False to os.link in scripts/atomic_write.py:154 and explorations/benchmarks/atomic_write.py:154; G2 (Low) enforce disjoint --observations-dir and --output-dir in compare_tools.py:578,618-621; H1 (Low) suppress FileNotFoundError in tool_observations.py:248 rollback unlink so original ObservationError is not masked. Forward fix lands on Stack #458.

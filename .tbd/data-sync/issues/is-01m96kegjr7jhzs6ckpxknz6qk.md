---
type: is
id: is-01m96kegjr7jhzs6ckpxknz6qk
title: "Harden atomic_write os.link follow_symlinks=False, disjoint observation dirs, and rollback FileNotFoundError (PR #441 G1/G2/H1)"
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
created_at: 2026-12-06T21:16:36.821Z
updated_at: 2026-12-06T21:16:36.821Z
---
Tracked from PR #441 Reviews G (security, https://github.com/jlevy/fdu/pull/441#issuecomment-7465022455) and H (correctness, https://github.com/jlevy/fdu/pull/441#issuecomment-7465022804), surviving at stack tip b484a258e: G1 (Low) pass follow_symlinks=False to os.link in scripts/atomic_write.py:154 and explorations/benchmarks/atomic_write.py:154; G2 (Low) enforce disjoint --observations-dir and --output-dir in compare_tools.py:578,618-621; H1 (Low) suppress FileNotFoundError in tool_observations.py:248 rollback unlink so original ObservationError is not masked. Forward fix lands on Stack #458.

---
type: is
id: is-01m9c2xm9by31ghk8kj9j9t208
title: Fix open_private_atomic_at temp leak when os.fstat fails before staged assignment
kind: bug
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
review: null
created_at: 2026-12-09T00:23:12.937Z
updated_at: 2026-12-09T02:23:06.265Z
closed_at: 2026-12-09T02:23:06.265Z
close_reason: "Resolved on Stack #458 in PR #488 (d7bf8d991): unlinked temporary before closing descriptor on setup failure when staged is None across both byte-identical atomic_write.py copies with ordering unit test; 25/25 hosted CI green."
resolution: null
duplicate_of: null
---
In scripts/atomic_write.py:174-190 and explorations/benchmarks/atomic_write.py:174-190, if os.fstat(descriptor) fails or raises before staged is assigned, staged stays None so is_staged_file returns False and the freshly created O_CREAT|O_EXCL temporary file is never unlinked. Unlink temporary before closing descriptor when staged is None (descriptor is still open, so the inode cannot have been recycled) and keep both copies byte-identical.

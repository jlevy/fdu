---
type: is
id: is-01m98tmty6jwy0f8nybgr03j05
title: Tie reported snapshot byte counts to the identified file handle
kind: bug
status: closed
priority: 3
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
hold: null
hold_until: null
review: null
created_at: 2026-12-07T18:00:52.932Z
updated_at: 2026-12-07T22:41:34.928Z
started_at: 2026-12-07T19:13:40.383Z
closed_at: 2026-12-07T22:41:34.928Z
close_reason: "Resolved in draft PR #485 (ca46358ce, head 14ac3fba9, Review B APPROVE #issuecomment-7494006105); ObservedFile<T>/identify_observed and sidecar_prologue_observed bind reported byte counts to the verified open handle in status_among, eliminating symlink_metadata/reopen TOCTOU; verified with unit tests + 300-iteration concurrent swap test and 27/27 CI green on #487."
resolution: null
duplicate_of: null
---
Inherited cache status can use size from an earlier path lookup with identity decoded from the next file handle opened at that name. Return the verified handle length with the identity and include replacement tests.

---
type: is
id: is-01m98tms385af4cve9zcxprvsj
title: Require cache ownership evidence from the stale staging-file cleanup
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
hold: null
hold_until: null
review: null
created_at: 2026-12-07T18:00:51.045Z
updated_at: 2026-12-07T22:41:34.568Z
started_at: 2026-12-07T19:13:39.513Z
closed_at: 2026-12-07T22:41:34.568Z
close_reason: "Resolved in draft PR #485 (ca46358ce, head 14ac3fba9, Review B APPROVE #issuecomment-7494006105); clear_leftover checks snapshot::is_cache_file and reap_stale_temporaries verifies role, strict {pid}.{16-hex}.{seq} discriminator, symlink_metadata/is_cache_file/age precheck, and opened regular-file age + empty-or-role-magic header; 27/27 CI green on #487."
resolution: null
duplicate_of: null
---
Inherited automatic cleanup in snapshot.rs identifies old siblings by a target prefix and age alone. Require shared file-kind, staging-name and content-role checks before removal. Keep foreign files with similar names and prevent metadata from following links. Track ahead of release publication.

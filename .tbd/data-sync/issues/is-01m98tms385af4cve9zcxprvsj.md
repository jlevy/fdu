---
type: is
id: is-01m98tms385af4cve9zcxprvsj
title: Require cache ownership evidence from the stale staging-file cleanup
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
created_at: 2026-12-07T18:00:51.045Z
updated_at: 2026-12-07T18:00:51.045Z
---
Inherited automatic cleanup in snapshot.rs identifies old siblings by a target prefix and age alone. Require shared file-kind, staging-name and content-role checks before removal. Keep foreign files with similar names and prevent metadata from following links. Track ahead of release publication.

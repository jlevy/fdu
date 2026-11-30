---
type: is
id: is-01m8prejjm7ahbn0g4ggkg8ygv
title: A watch that cannot start names the refused path and keeps its OS error
kind: bug
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8preh7828b7k7bfbe4bac01
hold: null
hold_until: null
created_at: 2026-11-30T17:36:10.836Z
updated_at: 2026-11-30T20:23:28.348Z
started_at: 2026-11-30T17:36:15.826Z
closed_at: 2026-11-30T19:50:04.538Z
close_reason: "Fixed in 68a88979 and 5cb5e96b (draft PR #218, stack #221)."
resolution: null
duplicate_of: null
---
watch::notify_error wraps every notify error as io::Error::other at the watched root, so the error names the root rather than the directory notify refused, has no raw OS error (Python FilesystemError.errno is None), and its message embeds notify's Debug of the path list. Keep notify's io::Error and its first path, and map MaxFilesWatch and PathNotFound to their io kinds.

## Notes

Fixed in 68a88979 on claude/metabrowser-up-1-correctness, draft PR #218 (stack #221).

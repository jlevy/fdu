---
type: is
id: is-01m8prejjm7ahbn0g4ggkg8ygv
title: A watch that cannot start names the refused path and keeps its OS error
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8preh7828b7k7bfbe4bac01
hold: null
hold_until: null
created_at: 2026-11-30T17:36:10.836Z
updated_at: 2026-11-30T17:36:15.826Z
started_at: 2026-11-30T17:36:15.826Z
---
watch::notify_error wraps every notify error as io::Error::other at the watched root, so the error names the root rather than the directory notify refused, has no raw OS error (Python FilesystemError.errno is None), and its message embeds notify's Debug of the path list. Keep notify's io::Error and its first path, and map MaxFilesWatch and PathNotFound to their io kinds.

---
type: is
id: is-01m8prekadmqaja2fqgp7k9afh
title: One unreadable directory refuses observation of the whole root on inotify
kind: bug
status: closed
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
labels: []
dependencies: []
parent_id: is-01m8preh7828b7k7bfbe4bac01
created_at: 2026-11-30T17:36:11.597Z
updated_at: 2026-11-30T20:23:28.348Z
closed_at: 2026-11-30T19:50:05.496Z
close_reason: "Fixed in 3601097d, reworked in 8ae1aa5a after review (draft PR #219, stack #221). Registering from listed directories is left to fdu-eru0."
resolution: null
duplicate_of: null
---
notify's inotify backend adds a recursive watch by walking the tree and stops at the first directory inotify_add_watch refuses (EACCES), so Watcher::new fails and fdu --watch, Index.watch, and an observed OpenedIndex fail for the whole root, though a one-shot report reads the same tree with a permission warning. Observe around such a directory: watch every directory fdu can, report nothing new (the walk already reports the unreadable directory as a permission issue with partial coverage), and keep observing the rest. Reproduce as root without CAP_DAC_OVERRIDE and CAP_DAC_READ_SEARCH.

## Notes

Fixed in 3601097d on claude/metabrowser-up-2-watch-unreadable, draft PR #219 (stack #221).

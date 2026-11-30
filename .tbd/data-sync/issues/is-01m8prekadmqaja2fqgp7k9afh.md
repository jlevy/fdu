---
type: is
id: is-01m8prekadmqaja2fqgp7k9afh
title: One unreadable directory refuses observation of the whole root on inotify
kind: bug
status: open
priority: 1
version: 1
labels: []
dependencies: []
parent_id: is-01m8preh7828b7k7bfbe4bac01
created_at: 2026-11-30T17:36:11.597Z
updated_at: 2026-11-30T17:36:11.597Z
---
notify's inotify backend adds a recursive watch by walking the tree and stops at the first directory inotify_add_watch refuses (EACCES), so Watcher::new fails and fdu --watch, Index.watch, and an observed OpenedIndex fail for the whole root, though a one-shot report reads the same tree with a permission warning. Observe around such a directory: watch every directory fdu can, report nothing new (the walk already reports the unreadable directory as a permission issue with partial coverage), and keep observing the rest. Reproduce as root without CAP_DAC_OVERRIDE and CAP_DAC_READ_SEARCH.

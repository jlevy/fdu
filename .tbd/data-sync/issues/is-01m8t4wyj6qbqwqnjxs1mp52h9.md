---
type: is
id: is-01m8t4wyj6qbqwqnjxs1mp52h9
title: Coarse timestamps can keep a rewritten file's content fingerprint (no racy-clean rule)
kind: bug
status: open
priority: 2
version: 1
labels: []
dependencies: []
created_at: 2026-12-02T01:11:28.043Z
updated_at: 2026-12-02T01:11:28.043Z
---
A content record is reused when the file's fingerprint (size and modification time, among its parts) equals the one the record was written under. On a filesystem with coarse timestamps (NTFS records 100 ns, but FAT and some network filesystems are coarser; on Windows the modification time a writer observes can also advance in 15.625 ms ticks), a file rewritten within the same tick and at the same size keeps its fingerprint, so a run serves the record of its earlier contents. Nothing applies a racy-clean rule like Git's index, which treats an entry whose modification time is not older than the index write as possibly stale and re-reads it.

Per-unit caching (PR #241, fdu-mla0) makes this last longer: a unit's set is rewritten only when that unit changed, so a stale record in, say, the code set can outlive many runs that only wanted words, where the single sidecar was replaced by any analyzed run.

Found by review C on #241 (finding C5). Decide whether to record the sidecar's write instant (or the pass's start) and treat a record whose file's modification time is not older than it as unverified, re-reading it once; measure what that costs on a warm run, and test it with a fixture that rewrites a file at the same size within one timestamp tick.

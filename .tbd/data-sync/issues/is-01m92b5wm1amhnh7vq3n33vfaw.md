---
type: is
id: is-01m92b5wm1amhnh7vq3n33vfaw
title: Prepare explicit Python graph facts through the verified source reader
kind: task
status: in_progress
priority: 1
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m8x2dmek62mj5pkmafe1yxtb
child_order_hints:
  - is-01m92cmmhsj3zapr42g66xjtpe
  - is-01m92d4xxs3a0pcrzz5f5j0qdq
  - is-01m92de1ym9fy18p0yfc8zx733
  - is-01m969a7b94rhnja1ptc15x9kq
hold: null
hold_until: null
created_at: 2026-12-05T05:35:07.904Z
updated_at: 2026-12-06T18:19:30.532Z
started_at: 2026-12-05T05:35:18.646Z
---
Add an explicit production preparation seam for a selected, caller-supplied Python source provider. Use existing verified source reads and revision-qualified declaration admission, schedule independent of metric cache hits, and retain typed success/refusal evidence over the same inventory. Preserve normal metric answers; leave bundled parser distribution, cross-file targets, sidecar persistence and CLI/Python wiring in their own layers.

## Notes

Local source-only implementation on codex/explicit-python-graph-preparation at 4629d8a31bd01bc1527c64aa87b24da2db862fec. Based on wire 1544b983 and no-ff merge 2b507ebd of pinned #418 fix f92e704e. Added PreparedCapture::prepare_python_graph with explicitly supplied trusted PythonSourceProvider and required bounds; streams owned typed applicability/refusal/admitted-facts outcomes carrying producer, snapshot, root/path key, entry revision and fingerprint. Source reads reuse original-byte verification independently of metric cache readiness, with no metric preparation/commit, index clone, implicit parser discovery, dependency, graph cache, cross-file links, or product CLI/Python wiring. Existing declaration validation and cumulative admission budget are shared with retained-slot proofs. Seven default boundary tests plus an ignored existing real-parser worker qualification authored. Passed rustfmt --check, git diff --check, module names (136 files), admission routing, atomic writes (350 files), warning policy; static comparison proves unchanged existing reader/downstream metric implementation. No Rust compilation/tests, make check, cross-lint or real-parser execution due unavailable spud-ext2; parent owns hosted validation and parent merges. In-process provider must bound transient allocation/work; future external adapter must enforce transport and deadline bounds. Keep in progress pending validation.

---
type: is
id: is-01mbaybgs3fyn54dnznk884gwm
title: Avoid ExtTallyMap clone on symlink-only ignored partitions and record quiet-host perf-compare for RollUpSummary fields (#522 C8, C9)
kind: task
status: open
priority: 3
version: 1
labels: []
dependencies: []
created_at: 2027-01-02T10:15:34.433Z
updated_at: 2027-01-02T10:15:34.433Z
---
Follow-up from PR #522 Performance Review C (C8, C9): (1) record paired make perf-compare evidence on a quiet nominated host for the +24 B InternedRollUp fields and avoid cloning ExtTallyMap when only scalar non-file leaf counts diverge on ignored symlinks; (2) consider boxing ReportRequest/Filter in ReadProjection and compacting EntryValue.rollup before 0.9 API freeze.

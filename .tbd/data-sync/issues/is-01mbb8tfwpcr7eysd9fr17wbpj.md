---
type: is
id: is-01mbb8tfwpcr7eysd9fr17wbpj
title: "Decision 1: Keep vanished_entries on internal Counts only for 0.8.x (no fdu.report/14 or ScanReport bump)"
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2027-01-01-vanished-entries-and-now-reference.md
labels:
  - decision
dependencies: []
parent_id: is-01mba9kn4set8fkwt0t8k25dj2
review: null
review_changed_at: 2027-01-02T18:31:05.015Z
created_at: 2027-01-02T13:18:30.805Z
updated_at: 2027-01-02T18:31:05.015Z
closed_at: 2027-01-02T18:31:05.015Z
close_reason: "Confirmed Option A by maintainer: keep vanished_entries on internal Counts only for 0.8.x"
resolution: null
duplicate_of: null
---
Question: Should vanished-entry counts be exposed in public ScanReport, CLI JSON (fdu.report/14), or ReadDiagnostics, or remain strictly on fdu_core::counters::Counts for 0.8.x?

Options:
A (Recommended / Tentative — implemented in PR #532): Keep Counts.vanished_entries on internal/observability fdu_core::counters::Counts only (zero fdu.report/14 schema bump, zero public ScanReport/ReadDiagnostics expansion).
B: Expose vanished_entries on ScanReport and/or fdu.report/14 JSON and ReadDiagnostics (requires defining cache-hit and partial-scan semantics and a schema/doc update).

Tentative answer (under project policy decisions: tentative): Option A. Keeps 0.8.x schemas and public types unchanged while giving benchmarks and tests exact vanished-entry telemetry.

Accountable decider for final sign-off: Maintainer (jlevy).

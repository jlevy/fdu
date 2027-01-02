---
type: is
id: is-01mbaf666ss78ydq6pra2wp8rg
title: "B7: Guarantee pinned instants survive system_time_to_nanos and define sub-tick behavior"
kind: task
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2027-01-01-vanished-entries-and-now-reference.md
labels: []
dependencies: []
parent_id: is-01mbaf0v3rgmn7qm04mevvwqxm
review: null
created_at: 2027-01-02T05:50:31.128Z
updated_at: 2027-01-02T05:50:59.190Z
closed_at: 2027-01-02T05:50:59.190Z
close_reason: "Fixed in 2cef43be0: parse_instant requires system_time_to_nanos(instant).is_some(), handles or rejects i64::MIN cleanly, defines Windows 100ns tick behavior, and tests @0.000000001 and ReportRequest.age_reference"
resolution: null
duplicate_of: null
---

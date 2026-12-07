---
type: is
id: is-01m98yt6trs9p4qf1g5hrgcewc
title: Remove the serde_json 1.0.157 cool-off exception after 2026-12-21
kind: bug
status: open
priority: 1
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
created_at: 2026-12-07T19:13:43.253Z
updated_at: 2026-12-07T19:13:43.253Z
---
serde_json 1.0.157 was published 2026-12-07T03:08:15Z and clears the 14-day cool-off at 2026-12-21T03:08:15Z. After 2026-12-21T03:08:15Z, confirm serde_json 1.0.157 was not yanked, remove exception serde-json-1.0.157-rustsec-2026-0650 from supply-chain-policy.json, verify make supply-chain and cargo deny check, and close this bead.

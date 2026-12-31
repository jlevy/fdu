---
type: is
id: is-01mb4jd5t9fh2v5bvy05gyja0e
title: "Single-pass filtered CLI graph projection with optional per-file metrics and cumulative limit flags (#516 B.4, PR #519 A17)"
kind: feature
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10
labels:
  - structure
dependencies: []
parent_id: is-01mb3te8a43jges9pka9xg3wae
hold: null
hold_until: null
created_at: 2026-12-30T22:51:19.232Z
updated_at: 2026-12-31T11:03:09.254Z
started_at: 2026-12-31T11:03:09.252Z
---
From PR #519 Review A (A17): after B.1, CLI code-analysis consumers still run two independent scans (--view=files --analyze=code then --extract=graph), allowing membership/metric/symbol revision skew and host extension-allowlist drift (.hlean). Provide one optional CLI/engine graph projection (negotiated on fdu.graph/2) backed by one PreparedCapture and verified file identity that emits per-file metric outcomes, detected dialect, and extraction disposition alongside graph nodes/edges, distinguishes structural ancestor context from selected nodes, reconciles selected/inapplicable/capped/unread/parsed counts, and exposes existing cumulative extraction limits to CLI flags.

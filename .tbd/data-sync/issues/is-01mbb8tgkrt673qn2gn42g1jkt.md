---
type: is
id: is-01mbb8tgkrt673qn2gn42g1jkt
title: "Decision 2: Keep --extract --now refused on main until Stack #521 Layer 5 (#525) lands"
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2027-01-01-vanished-entries-and-now-reference.md
labels:
  - decision
dependencies: []
parent_id: is-01mba9kn4set8fkwt0t8k25dj2
review: pending
review_changed_at: 2027-01-02T13:18:32.199Z
created_at: 2027-01-02T13:18:31.543Z
updated_at: 2027-01-02T13:18:32.199Z
---
Question: Should PR #533 permit --extract --now immediately on main, or keep --extract refusing --now alongside --since/--before/--time until PR #525 admits time selection on --extract?

Options:
A (Recommended / Tentative — implemented in PR #533): Keep 'now' excluded from cli_graph_extraction.rs::ALLOWED on main so --extract refuses --now consistently with --since/--before/--time; add 'now' in a 1-line coordination update when #525 merges (works in either merge order).
B: Permit --extract --now as a no-op before --extract admits --since/--before.

Tentative answer (under project policy decisions: tentative): Option A. Avoids accepting a silent no-op flag on --extract on main while preserving conflict-free merge in either order with #525.

Accountable decider for final sign-off: Maintainer (jlevy).

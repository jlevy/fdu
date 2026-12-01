---
type: is
id: is-01m8qzw6dzxpd71s57v8wgqsmd
title: "PR #235 H1: Rust Section::Files::ignored_demoted doc omits the reverse case"
kind: bug
status: closed
priority: 4
version: 4
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qzv9jasvpp1cmd2btgtsqg
hold: null
hold_until: null
created_at: 2026-12-01T05:05:11.615Z
updated_at: 2026-12-01T16:53:05.121Z
started_at: 2026-12-01T05:05:17.438Z
closed_at: 2026-12-01T16:53:05.121Z
close_reason: "Fixed in f699d195 (PR #235); review I confirms; CI 46686215863 green."
resolution: null
duplicate_of: null
---
Low suggestion. crates/fdu-core/src/query/query_report.rs:1483-1489; the Python doc gives newer, or older under reverse. Review: https://github.com/jlevy/fdu/pull/235#issuecomment-7300807725

## Notes

Fixed locally in f699d195 on claude/fdu-up-e6-recent-ranking (Rust field doc gives the reverse case; REPORT_SCHEMA line left unchanged per the coordinator). Head becf3b68 (also carries the clippy 1.100 collapsible_if fix). NOT PUSHED; close after push and reply.

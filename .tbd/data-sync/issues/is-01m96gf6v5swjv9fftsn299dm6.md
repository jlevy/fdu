---
type: is
id: is-01m96gf6v5swjv9fftsn299dm6
title: Make cli::tests::help_places_progress_beside_color... resilient to 80-column PTY wrapping
kind: bug
status: closed
priority: 3
version: 2
labels: []
dependencies: []
review: null
created_at: 2026-12-06T20:24:33.876Z
updated_at: 2026-12-07T03:31:20.471Z
closed_at: 2026-12-07T03:31:20.471Z
close_reason: "Resolved and verified in PR #473 (383960d6 on Stack #458): help_places_progress_beside_color test now scans forward to the next -- option line after --color, verified at 80 columns and 23/23 hosted CI checks passed."
resolution: null
duplicate_of: null
---
crates/fdu/src/cli.rs:4633 asserts lines[color + 1].trim_start().starts_with("--progress <WHEN>"), which fails when cargo test runs attached to an 80-column PTY because clap wraps --color's '[default: auto]' onto the next line. Check that --progress is the next option after --color regardless of wrapping (matching the comment on line 4640).

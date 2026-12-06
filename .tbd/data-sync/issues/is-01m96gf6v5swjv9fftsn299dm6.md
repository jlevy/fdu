---
type: is
id: is-01m96gf6v5swjv9fftsn299dm6
title: Make cli::tests::help_places_progress_beside_color... resilient to 80-column PTY wrapping
kind: bug
status: open
priority: 3
version: 1
labels: []
dependencies: []
created_at: 2026-12-06T20:24:33.876Z
updated_at: 2026-12-06T20:24:33.876Z
---
crates/fdu/src/cli.rs:4633 asserts lines[color + 1].trim_start().starts_with("--progress <WHEN>"), which fails when cargo test runs attached to an 80-column PTY because clap wraps --color's '[default: auto]' onto the next line. Check that --progress is the next option after --color regardless of wrapping (matching the comment on line 4640).

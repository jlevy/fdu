---
type: is
id: is-01m96j88t3c725j1zxtc1zeb6y
title: "Emit stale-answer warning, parse --format case-insensitively, and avoid duplicate error causes in CLI graph extraction (PR #437 E1/E2/E3)"
kind: bug
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
review: null
created_at: 2026-12-06T20:55:43.668Z
updated_at: 2026-12-07T03:31:19.663Z
closed_at: 2026-12-07T03:31:19.663Z
close_reason: "Resolved and verified in PR #473 (383960d6 on Stack #458): emitted mandatory stale-answer stderr warning with STYLE_WARNING under --extract=graph --stale-ok, delegated --format parsing to Format::parse (case-insensitive JSON/JSONL), and replaced StreamError with fail_on_broken_pipe so Error::Io duplicate-cause elision is preserved. Independent Reviews A and B approved with 0 findings; 23/23 hosted CI checks passed."
resolution: null
duplicate_of: null
---
PR #437 Review E (correctness, https://github.com/jlevy/fdu/pull/437#issuecomment-7464747419), surviving unmodified at stack tip b484a258e: (1) E1 (Medium, crates/fdu/src/cli/cli_graph_extraction.rs:406,409,501,528-535): --extract=graph --stale-ok omits the mandatory 'warn: stale answer: ...' stderr line required by fdu-output-design.md:293-305, and pending-save warnings omit STYLE_WARNING styling. (2) E2 (Low, :429-435,480-481): --format checks raw lowercase strings instead of report_format::Format::parse, rejecting --format=JSON/JSONL. (3) E3 (Low, cli.rs:2348-2352,2430-2448 & cli_graph_extraction.rs:544-565): StreamError breaks finish() duplicate-cause elision for Error::Io. Forward fix lands on Stack #458.

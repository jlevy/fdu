---
type: is
id: is-01m96ssvba0zmvbs5zf1se0ajr
title: "Mark public AnalysisReport and AnalyzerCoverage #[non_exhaustive] before release (PR #254 D1)"
kind: bug
status: open
priority: 1
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
created_at: 2026-12-06T23:07:39.729Z
updated_at: 2026-12-06T23:07:39.729Z
---
Tracked from PR #254 Review D (correctness, https://github.com/jlevy/fdu/pull/254#issuecomment-7466681409), surviving at stack tip b484a258e: D1 (Medium, crates/fdu-core/src/content/content_analysis.rs:70,91): AnalysisReport and AnalyzerCoverage are publicly re-exported (fdu_core::content & OpenReport::analysis) with per-unit/per-outcome fields but lack #[non_exhaustive], creating a semver lock-in for future units/outcomes. Add #[non_exhaustive] (and check any sibling content_analysis/content_model public structs) before release. Forward fix lands on Stack #458.

---
type: is
id: is-01m9c2xk12kz2mga69xjb2fwkh
title: Fix checkNpmCiSegment nopt =-splicing and premature terminator bypass when maybeConsumed is true
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
review: null
created_at: 2026-12-09T00:23:11.632Z
updated_at: 2026-12-09T02:23:05.555Z
closed_at: 2026-12-09T02:23:05.555Z
close_reason: "Resolved on Stack #458 in PR #488 (d7bf8d991): tracked maybeSwallowed and sticky maybeTerminated across nopt =-splicing in scripts/check-supply-chain.mjs; verified 0 bypasses across 54,020 real-nopt differential fuzz cases and 0 false positives across all 6 workflows; 25/25 hosted CI green."
resolution: null
duplicate_of: null
---
Differential testing against real npm nopt in scripts/check-supply-chain.mjs:1244-1305 found 17/4,943 bypasses when an unrecognized value-taking flag sets maybeConsumed=true and the next token uses hasEq (e.g. npm ci --ignore-scripts --registry --prefix=-- --no-ignore-scripts, npm --registry --silent=--prefix ci, npm ci --ignore-scripts --json=--prefix --prefix=-- --no-ignore-scripts). Preserve swallowedByUnknown/maybeSwallowed across =-splicing so spliced -- cannot break and spliced value options cannot skip the next token.

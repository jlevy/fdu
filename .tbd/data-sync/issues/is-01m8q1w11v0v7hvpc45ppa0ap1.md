---
type: is
id: is-01m8q1w11v0v7hvpc45ppa0ap1
title: Every requested metric on every row (report answer model)
kind: task
status: closed
priority: 2
version: 20
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10.local
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
  - type: blocks
    target: is-01m8q1w2gmt73w027g1g8w0q8e
  - type: blocks
    target: is-01m8qbdbgeqndxjz34yt7wa2eg
  - type: blocks
    target: is-01m8qbdd52r4cy045e1b79bqfx
  - type: blocks
    target: is-01m8yg98e4fjb252xjhcs38ac5
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
child_order_hints:
  - is-01m8wkhjsn6ve36kax3exkxp9c
  - is-01m8wkhnttk3mwamn3k9b3r5gf
  - is-01m8wkhryt5q18kjyptdx65nsz
  - is-01m8wkhvt7ebh5hg7d95kf655d
  - is-01m8wkhy1t21cx776dm0vtp4r9
  - is-01m8wkj0ae7088vszvy2cx2eb0
hold: null
hold_until: null
review: null
created_at: 2026-11-30T20:20:48.823Z
updated_at: 2026-12-30T15:48:24.067Z
started_at: 2026-12-02T04:01:20.720Z
closed_at: 2026-12-30T15:48:24.067Z
close_reason: "Shipped in fdu 0.8.0 (row measures/type-mix fdu.report/14 #247, Lean/Lake file-type classification, and Lean 4 code-sloc counting #239)."
resolution: null
duplicate_of: null
---
Treemap use case, first step (PR #229 review A3, A10, A19, A23). List and tree rows carry every requested metric -- files, bytes, allocated bytes, and each requested content metric per population (code, comment, blank lines; words) -- not one sort_value; tree file nodes carry their classification so a tree consumer can color by language; optional per-directory language breakdowns. This is the next report schema version, presented by the CLI and Python in parity. It is new roll-up state, not only output: ContentRollUp holds one total today, and per-population content metrics and a per-directory language mix are new. Measure objects hold additive metrics only; pooled estimates (document_words, pages) go beside them, since they do not partition. Name populations and measures as File Rollup Format v0.1 does. The compact columnar serialization and the row-field projection are split out as fdu-1blp; the Metabrowser path at an opened root is fdu-77wc.

## Notes

Design (2026-12-01, branch claude/structure-3-row-metrics, recorded in the plan under "Row Metrics (Layer 3)" and open questions 13-17):
- Schema fdu.report/14.
- Rows carry `metrics`: population -> File Rollup Format measure object. Populations `all` and `unignored` (null where a row's ignored share is unknown or no rule was read). Measure: files, bytes, allocated_bytes, then every additive registry metric the request's analyzers own (null when no file of the population measured it).
- Pooled estimates beside, in `estimates` (logical_words, visible_logical_words, document_words) under words. MetricDef gains `rollup` (sum or pooled) and becomes non_exhaustive.
- Which rows: every list row and tree node when content analysis is requested; metadata-only reports unchanged (zero cost). Symlink/other rows null. Several-roots total, omissions, and remainders carry no content measures yet.
- Tree file nodes carry `classification` (list row's object), null on directories.
- Type mix: Selection::type_mix (--type-mix N|all, Python Selection(type_mix=N)), off by default, requires a list or tree view; directory rows get file-type breakdown with measure objects, ranked by FRF bounded-fallback rule, exact `others` with omitted_distinct_values.
- sort_value unchanged on list rows; equals metrics.all.<m> (additive) or estimates.all.<m> (pooled).
- Human output unchanged.

---
type: is
id: is-01m8we1wqjwbpnvgrd0px7eeqf
title: Decide the metrics preset and graph extraction boundary
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
hold: null
hold_until: null
created_at: 2026-12-02T22:29:56.076Z
updated_at: 2026-12-02T22:41:57.379Z
started_at: 2026-12-02T22:30:40.339Z
---
Review the draft split between numeric reports and explicit graph extraction in the scanner plan. Decide the metrics preset and transition from --analyze=all, CLI path disambiguation, extractor registration and output boundaries, graph provenance and identity, and the first parity and resource tests. Keep the report and extractor on one fdu-core inventory. Product changes follow design review.

## Notes

The draft Reports and Extraction section in PR #247 at 1dbe625b proposes --analyze=metrics for lines, code and words, keeping --analyze=all pinned during transition. Broader requested metrics can use the registry-backed report measure map. A separately versioned graph extraction operation should use the same fdu-core inventory and file keys, with bounded, versioned built-in extractor registration. Confirm CLI path disambiguation, graph output shape and streaming bounds, and cross-surface parity before choosing the interface. Design remains open; no current CLI changes.

Consider --analyze=graph as the user-facing graph-analysis preset. Normalize it to the structure analyzer and choose the bounded graph view only when the caller omits --view. This follows the CLI's existing analyzer-default view convention. A bare --view=graph can project file and directory metadata without reading contents. Keep bulk graph export explicit and separately versioned. Compare this spelling with an extraction command or flag before choosing the public interface. Fixture cases should distinguish analyzer cost, the inferred view, an explicit view, and bulk graph output. Keep graph and metrics composable through the same engine selection and producer registry.

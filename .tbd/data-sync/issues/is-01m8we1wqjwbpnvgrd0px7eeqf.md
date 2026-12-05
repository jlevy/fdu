---
type: is
id: is-01m8we1wqjwbpnvgrd0px7eeqf
title: Decide the metrics preset and graph extraction boundary
kind: task
status: in_progress
priority: 2
version: 18
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: claude-code@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8x2dmek62mj5pkmafe1yxtb
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
child_order_hints:
  - is-01m8wjvxnbn4asr81h0e4tv8aq
  - is-01m8wjvy279t0hpkdpjph4pgep
  - is-01m8wjvyg39b7989e0bz454tym
  - is-01m8wjvyxfnwayh1p1jqyha5pv
  - is-01m8wjvza9dbjdjjkrngfa6yhx
  - is-01m8wjvzqbzkxp2ysw5605pbc4
  - is-01m8wvwmw4rcpvjhxmnrqf0k4a
  - is-01m8wzgkfewt45mepgcmzheqat
  - is-01m8z2c18wtmpprtp2gbtz5p54
  - is-01m92ntt0m7nrwnvcqqxgp4r72
hold: null
hold_until: null
created_at: 2026-12-02T22:29:56.076Z
updated_at: 2026-12-05T08:41:19.123Z
started_at: 2026-12-02T22:30:40.339Z
---
Review the draft split between numeric reports and explicit graph extraction in the scanner plan. Decide the metrics preset and transition from --analyze=all, CLI path disambiguation, extractor registration and output boundaries, graph provenance and identity, and the first parity and resource tests. Keep the report and extractor on one fdu-core inventory. Product changes follow design review.

## Notes

The draft Reports and Extraction section in PR #247 at 1dbe625b proposes --analyze=metrics for lines, code and words, keeping --analyze=all pinned during transition. Broader requested metrics can use the registry-backed report measure map. A separately versioned graph extraction operation should use the same fdu-core inventory and file keys, with bounded, versioned built-in extractor registration. Confirm CLI path disambiguation, graph output shape and streaming bounds, and cross-surface parity before choosing the interface. Design remains open; no current CLI changes.

Consider --analyze=graph as the user-facing graph-analysis preset. Normalize it to the structure analyzer and choose the bounded graph view only when the caller omits --view. This follows the CLI's existing analyzer-default view convention. A bare --view=graph can project file and directory metadata without reading contents. Keep bulk graph export explicit and separately versioned. Compare this spelling with an extraction command or flag before choosing the public interface. Fixture cases should distinguish analyzer cost, the inferred view, an explicit view, and bulk graph output. Keep graph and metrics composable through the same engine selection and producer registry.

Maintainer direction: optional graph analysis should enable three levels over the same file inventory. Numeric reports expose requested graph-derived measures, such as function counts and cyclomatic complexity when available, without loading a full graph. Interactive visuals consume a bounded projection. Batch tooling needs an explicit whole-scope graph export with a separate schema, stable file and entity keys, and visible coverage. Treat --analyze=graph as the preferred preset spelling for review. Keep the bulk request spelling, record grammar, and exact guards open.

Proposed batch acceptance: stream JSON Lines with a schema/scope/provenance header, file and entity node records, relationship records with stable endpoint keys, and a terminal summary containing completion status, coverage and counts. The visual node and edge budgets cannot silently limit this artifact. Protective extraction limits and unsupported files are reported. A missing terminal record identifies a cut-off dump. Check a streaming consumer on a large tree, match output from cold and retained runs apart from documented provenance, and verify stable joins with same-inventory report rows. Test an interrupted export and a fully emitted export with capped input separately. Measure exporter memory and throughput and avoid a second complete graph buffer. Verify that metrics and previews remain small when graph export is never requested.

The updated specs at 7feaa84e recommend retiring --analyze=all in the feature release in favor of --analyze=metrics for exactly the existing workload. --analyze=graph opts into structure and supports graph metrics or bounded visuals; bulk export is a distinct request over the same index. docs/project/specs/active/schemas/graph-export.schema.yaml is the draft fdu.graph/1 contract for JSON and YAML documents and JSON Lines records. The bulk specification requires terminal coverage, stable joins, and record-order/reference/count checks. Softschema 0.9.1 validated the document and six stream records and rejected five malformed structural cases. Local stream checks rejected four framing or relationship errors. Exact bulk CLI spelling, complete producer integration and scale validation remain in this bead.

The validated fdu.graph/1 draft now lives at docs/project/specs/active/schemas/graph-export.schema.json. explorations/code-structure/graph_schema.py record yields its separate self-contained JSON Lines record root. Softschema 0.9.1 and an independent JSON Schema pass confirmed both roots and rejected cross-shape use. File/inventory joining, extraction coverage and freshness, and producer identity remain design decisions.

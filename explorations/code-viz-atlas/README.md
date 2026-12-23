# Deep Code and Lean Visualization Atlas

A standalone, zero-dependency exploration of 13 high-density Canvas2D visual paradigms
for understanding whole software repositories and Lean 4 formalization trees at full
scale. It renders every active file, symbol outline, Markdown page skeleton, structured
data schema, git timeline, and dependency structure across the entire `fdu` repository
alongside a realistic 210-file Lean 4 formalization dataset.

No dependency, build feature, or runtime surface is added to `fdu-core`, `fdu`, or
`fdu-py`. Every file in this directory is self-contained so individual plates and shared
interaction primitives can be promoted into production `fdu` or `metabrowser` views as
winners are selected.

## Quick Start

Requires Python 3.12 or newer (standard library only).
From the repository root:

```shell
python3 explorations/code-viz-atlas/build_atlas.py
```

On the first run, `build_atlas.py` extracts fresh `fdu.graph/1` fixtures from the
current checkout into `explorations/code-viz-atlas/fixtures/`, enriches them with git
history, Markdown page skeletons, data schemas, and line-numbered source previews, and
assembles a single offline HTML file at
`explorations/code-viz-atlas/dist/deep-code-viz-atlas.html`.

Pass `--refresh-fixtures` to re-extract graph fixtures after repository edits, or
`--fonts-dir <dir>` (or `ATLAS_FONTS_DIR`) to embed local `Source Sans 3 Variable` and
`PT Serif` WOFF2 webfonts inline for offline fidelity.
Without custom fonts, the atlas falls back cleanly to system sans, serif, and monospace
faces.

```shell
python3 explorations/code-viz-atlas/build_atlas.py --refresh-fixtures
python3 -m unittest discover -s explorations/code-viz-atlas -p 'test_*.py'
```

## Design Principles

Every plate, miniature thumbnail, tooltip, color scale, and zoom transition in this
exploration follows the seven invariants recorded in
[design-principles.md](design-principles.md):

1. **Zoomability:** Hovering any file opens an anchored high-fidelity Tall
   Long-Thumbnail preview (never auto-opening a modal on hover).
   Clicking a file mark pins the preview, and clicking the thumbnail document (or
   clicking the pinned mark again) expands that thumbnail via a continuous FLIP morph
   into a near-full-height (`94 vh`) Full-Document Reader displaying the complete
   syntax-highlighted source code, rendered `PT Serif` Markdown prose (including tables
   and collapsible frontmatter), or structured data—flanked by the same thumbnail as an
   interactive scroll minimap on the left and clickable outline and dependency
   navigation on the right.
   Every plate stage also supports live `1× → 4×` Canvas2D vector zoom and drag-to-pan.
2. **Proportional Prominence:** Headings, primary declarations (`struct`, `trait`,
   `enum`, `theorem`, `sorry`), and structural hubs carry visual weight while paragraph
   lines, code fences inside doc thumbnails, and passive leaves recede.
3. **Immediate Visibility:** A live file-type distribution bar, Retina-legible miniature
   headings, inline landmark declaration names, and whole-repo accounting surface real
   information immediately at rest.
4. **Stable Anchoring:** Tooltips anchor strictly to items or compact enclosing regions
   with `0.00 px` pointer jiggle.
5. **Identity-Preserving Hover and Restrained Motion:** Hover focus scales larger and
   deepens or lifts the mark’s own hue (`hoverFill`) without swapping natural colors to
   blue, paired with `150–180 ms` transitions.
6. **Typography and Architectural Geometry:** `Source Sans 3` for UI and tabular
   numbers, `PT Serif` for editorial and document headings, system monospace for code,
   and square `0 px` frames with rounded corners reserved for semantic filter pills and
   compact tags.
7. **Unified OKLCH Color System:** Light and Dark UI tokens, syntax colors, file-age
   recency ramps, and 57-family file-type colors aligned with `metabrowser`.

## The 13 Visual Plates

| Plate | Renderer | Visual Paradigm |
| --- | --- | --- |
| 01 | `genome` | Genome and Chromosome Synteny Browser (symbol-DNA barcodes + coupling ridges + click-to-magnify locus) |
| 02 | `blueprint_wall` | Whole-Repo Object-Mnemonic Contact Sheet (code outlines, Retina Markdown pages, data schema ledgers) |
| 03 | `boundary_blueprint` | Logical System-Boundary and Abstraction-Layer Blueprint (interface port walls + click-to-drill zoom) |
| 04 | `bowtie` | Bow-Tie / Onion Core-Periphery Gravity Well (Tarjan SCC nucleus, hop wings, detached halo) |
| 05 | `tectonics` | Geological Tectonics and Stratigraphic Cross-Section (symbol-mineral masonry + `sorry` fault lines) |
| 06 | `pcb` | PCB / VLSI Architectural Backplane and Orthogonal Manhattan Signal Bus |
| 07 | `watershed` | Hydrological Watershed and Transitive Impact River Basin (Strahler widths + chokepoint dams) |
| 08 | `small_multiples` | Tufte Small-Multiples Architectural X-Ray Atlas (skylines + corner N×N coupling spark-matrices) |
| 09 | `chronicle_strata` | Temporal Evolution Chronicle and Growth Streamgraph (real git birth/edit timestamps + playback) |
| 10 | `scatter_terrain` | Size × Coupling × Churn Terrain with Category Glyphs and Iso-Density Contours |
| 11 | `spine_ribs` | Architectural Vertebral Spine and Category Ribs (power-law hub backbone + peripheral ribs) |
| 12 | `hive_loom` | Radial 4-Axis Hive Plot and Cross-Boundary Loom (zero-jitter metric coordinates) |
| 13 | `itol_mandala` | iTOL Radial Tree-of-Code with 5 Concentric Trait Rings and On-Demand Core Chords |

## File Layout and Promotion Path

The exploration is intentionally factored along clean module boundaries so selected
visuals can migrate into `fdu` or `metabrowser` without untangling a monolith:

| File | Responsibility | Promotion Boundary |
| --- | --- | --- |
| `extract_fdu_graph.py` | Standalone stdlib `fdu.graph/1` extractor over `crates/` and the full repo | Swap 1:1 with native `fdu-core` graph JSON emission once schema stabilizes |
| `atlas_data.py` | Pure graph enrichment (Tarjan SCC, watershed mass, git history, doc/data/source previews, Lean 4 dataset) | Reusable pre-render projection layer over any `fdu.graph/1` input |
| `metabrowser_palette.py` | Self-contained 57-family OKLCH Light and Dark color registry snapshot | Replace with live `metabrowser` registry import when embedded there |
| `atlas_views_a.js`–`d.js` | Pure Canvas2D renderers with uniform signature `(ctx, w, h, ds, state, pal) -> { hitTest, onClick?, onDrag? }` plus `drawLongThumbnail` and `hoverFill` | Lift any individual plate function and shared helpers directly into production UI |
| `atlas_app.js` and `atlas.css` | Interactive shell, file-type bar, anchored tooltips, Deep Content Reader, and `1× → 4×` vector zoom/pan | Reference implementation of the interaction primitives in `design-principles.md` |
| `build_atlas.py` | Atomic standalone HTML assembler (zero runtime external dependencies) | Optional static bundle exporter |
| `test_atlas.py` | Stdlib end-to-end smoke test verifying extraction, enrichment, assembly, and path hygiene | Keep alongside promoted modules as a contract test |

Generated artifacts (`fixtures/` and `dist/`) are ignored by Git and regenerated on
demand.

## Active Roadmap

For the systematic five-tier Retina multi-resolution document renderer (Document Display
List IR, mip-cached Tier 1 contact-sheet atlases, Tier 2 fit ribbons, virtualized
`512 px` Tier 3 scrollable zoomable mini-ribbons, physical-pixel per-element LOD, and
Tier 4 DOM scaling), see
[plan-2026-12-23-zoomable-retina-document-pyramid.md](../../docs/project/specs/active/plan-2026-12-23-zoomable-retina-document-pyramid.md).

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->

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
4. **Calm 2-Slot Stage Docking and Safe-Triangle Reachability:** Preview cards park in
   one calm plate corner (`tooltip_dock.js`) with `0.00 px` movement while sweeping
   sibling items, zero border repulsion, and a safe-triangle hover corridor so moving
   across intervening marks onto the tooltip always reaches its expandable VizDoc
   thumbnail.
5. **Identity-Preserving Hover and Unified Motion:** Every DOM control, distribution
   segment, and Canvas2D plate across both atlases shares `metabrowser`’s motion tokens
   (`--viz-hover-duration: 120ms`, `--viz-layout-duration: 180ms`,
   `--transition-fast: 150ms`, `--motion-reveal: 180ms`, `--viz-data-mark-hover-filter`)
   via `canvas_motion.js`, deepening or lifting a mark’s own hue without recoloring and
   respecting `prefers-reduced-motion`.
6. **Typography and Architectural Geometry:** `Source Sans 3` (with `tabular-nums`) for
   all data information, telemetry, UI chrome, chrome prose, tables, and filenames;
   `PT Serif` strictly for rendered document text and appropriate editorial titles;
   system monospace for source code; and square `0 px` frames with rounded corners
   reserved for semantic filter pills and compact tags.
7. **Unified OKLCH Color System:** Light and Dark UI tokens, syntax colors, file-age
   recency ramps, and 57-family file-type colors aligned with `metabrowser`.

## The 13 Visual Plates

| Plate | Renderer | Visual Paradigm |
| --- | --- | --- |
| 01 | `genome` | Genome and Chromosome Synteny Browser (symbol-DNA barcodes, coupling ridges, and click-to-magnify locus) |
| 02 | `blueprint_wall` | Whole-Repo Object-Mnemonic Contact Sheet (code outlines, Retina Markdown pages, data schema ledgers) |
| 03 | `boundary_blueprint` | Logical System-Boundary and Abstraction-Layer Blueprint (interface port walls and click-to-drill zoom) |
| 04 | `bowtie` | Bow-Tie / Onion Core-Periphery Gravity Well (Tarjan SCC nucleus, hop wings, detached halo) |
| 05 | `tectonics` | Geological Tectonics and Stratigraphic Cross-Section (symbol-mineral masonry, Retina cards, and curved dependency arcs) |
| 06 | `pcb` | PCB / VLSI Architectural Backplane and Orthogonal Manhattan Signal Bus |
| 07 | `watershed` | Hydrological Watershed and Transitive Impact River Basin (Strahler widths and chokepoint dams) |
| 08 | `small_multiples` | Tufte Small-Multiples Architectural X-Ray Atlas (skylines and corner N×N coupling spark-matrices) |
| 09 | `chronicle_strata` | Temporal Evolution Chronicle and Growth Streamgraph (real git birth/edit timestamps and playback) |
| 10 | `scatter_terrain` | Size × Coupling × Churn Terrain with Category Glyphs and Iso-Density Contours |
| 11 | `spine_ribs` | Architectural Vertebral Spine and Category Ribs (power-law hub backbone and peripheral ribs) |
| 12 | `hive_loom` | Radial 4-Axis Hive Plot and Cross-Boundary Loom (zero-jitter metric coordinates) |
| 13 | `itol_mandala` | iTOL Radial Tree-of-Code with 5 Concentric Trait Rings and On-Demand Core Chords |

## Mathlib4 Code River and Multi-Granularity Atlas

To stress-test the visual language and `VizDoc` on an extreme-scale Lean 4 repository
(`leanprover-community/mathlib4`: 9,355 modules, 2.48M LOC, 264k Lean 4 declarations,
25,111 acyclic import edges up to depth `L181`, and 37,160 merged PRs across 68 months),
this directory also ships a reusable ThemeRiver storyline engine (`code_river.js`) and
six dedicated `mathlib4` plates:

| Plate | Renderer | Visual Paradigm |
| --- | --- | --- |
| M1 | `living_river` | Living Code River and Layered PR/Entity Storyline (4 layout modes, velocity bars, milestones, refactoring shockwaves, and cross-domain currents) |
| M2 | `multi_granularity` | Multi-Granularity Mathematical Universe (`L0` 36 Areas → `L1` Packages → `L2` `.lean` Modules with `VizDoc` Retina inspection) |
| M3 | `axiomatic_backbone` | Axiomatic and Typeclass Backbone (Depth-Stratified Code River, Top-24 Chokepoint Tower, and 18×18 Directed Coupling Matrix) |
| M4 | `domain_multiples` | Mathematical Domain X-Ray Small Multiples with Synchronized 68-Month Mini Code Rivers |
| M5 | `pr_terrain` | PR Pulse × Import Depth × Complexity Terrain with Synchronized River Scrubbing |
| M6 | `phylo_mandala` | Concentric Phylogenetic Wheel (5 Outer Trait Rings, 180-Package or 36-Area Granularity, and Hollow-Core Chords) |

Build against any local `mathlib4` clone (including a fast blobless clone via
`git clone --filter=blob:none https://github.com/leanprover-community/mathlib4.git`):

```shell
python3 explorations/code-viz-atlas/build_mathlib4_atlas.py --mathlib-repo /path/to/mathlib4
```

## File Layout and Promotion Path

The exploration is intentionally factored along clean module boundaries so selected
visuals can migrate into `fdu` or `metabrowser` without untangling a monolith:

| File | Responsibility | Promotion Boundary |
| --- | --- | --- |
| `extract_fdu_graph.py` | Standalone stdlib `fdu.graph/1` extractor over `crates/` and the full repo | Swap 1:1 with native `fdu-core` graph JSON emission once schema stabilizes |
| `atlas_data.py` | Pure graph enrichment (Tarjan SCC, watershed mass, git history, doc/data/source previews, Lean 4 dataset) | Reusable pre-render projection layer over any `fdu.graph/1` input |
| `metabrowser_palette.py` | Self-contained 57-family OKLCH Light and Dark color registry snapshot | Replace with live `metabrowser` registry import when embedded there |
| `vizdoc.js`, `vizdoc.mjs`, `vizdoc.d.ts` | Standalone, zero-dependency five-scale Retina document renderer (`DisplayList` IR `vizdoc-ir/1`, `LodPolicy`, `SurfaceBudget`, `L1 CardAtlas`, `L2 FitStrip`, `L3 TileRibbon`, `L4 DomReader` helpers) with Node ESM facade and TypeScript definitions | Extract directly as a standalone package or JavaScript-only `metabrowser` plugin |
| `metabrowser-plugin-example/` | Runnable JavaScript-only `metabrowser` Plugin SDK adapter (`plugin.toml`, `index.js`, `styles.css`, `README.md`) implementing staged-handoff `cancelPending()` and `dispose()` | Copy `vizdoc.js` beside `plugin.toml` to load directly inside `metabrowser` |
| `test_vizdoc.mjs` | Deterministic Node structural contract test suite for `vizdoc.js` | Keep alongside `vizdoc.js` as its standalone contract gate |
| `atlas_views_a.js`–`d.js` | Pure Canvas2D renderers with uniform signature `(ctx, w, h, ds, state, pal) -> { hitTest, onClick?, onDrag? }` plus `drawLongThumbnail` and `hoverFill` | Lift any individual plate function and shared helpers directly into production UI |
| `atlas_app.js` and `atlas.css` | Interactive shell, file-type bar, anchored pointer-excluded tooltips, Deep Content Reader, and `1× → 4×` vector zoom/pan | Reference implementation of the interaction primitives in `design-principles.md` |
| `build_atlas.py` | Atomic standalone HTML assembler (zero runtime external dependencies) | Optional static bundle exporter |
| `code_river.js` and `test_code_river.mjs` | Standalone reusable ThemeRiver / Code River storyline engine (`silhouette`, `wiggle`, `stacked`, `normalized`, composable overlays, and `drawMiniRiver`) with Node contract tests | Reuse across any repository timeline or depth-stratified composition view |
| `extract_mathlib4.py` and `build_mathlib4_atlas.py` | Hardened `mathlib4` Lean 4 module-system DAG, declaration anatomy, and 37k-PR git-history extractor plus standalone HTML builder | Standalone `mathlib4` exploration pipeline |
| `mathlib4_views_a.js`, `mathlib4_views_b.js`, `mathlib4_app.js` | Six specialized `mathlib4` plates (M1–M6) wired to `CodeRiver` and `VizDoc` L2/L3/L4 Lean 4 source inspection | Lift individual plates or `CodeRiver` overlays directly into production UI |
| `test_atlas.py` and `test_mathlib4_atlas.py` | Stdlib end-to-end and security smoke tests verifying extraction, `.git/config` hardening, path containment, assembly, `test_vizdoc.mjs`, `test_code_river.mjs`, and path hygiene | Keep alongside promoted modules as contract tests |

Generated artifacts (`fixtures/` and `dist/`) are ignored by Git and regenerated on
demand.

## Active Roadmap

For **VizDoc**, the standalone, plugin-ready five-scale Retina document renderer
(`DisplayList` IR, mip-cached `CardAtlas`, `FitStrip`, virtualized `512 px`
`TileRibbon`, physical-pixel `LodPolicy`, and bounded `DomReader`), see the durable
[VizDoc Architecture Specification](../../docs/project/architecture/vizdoc-architecture.md)
and the delivery plan in
[plan-2026-12-23-vizdoc-multiscale-document-rendering.md](../../docs/project/specs/active/plan-2026-12-23-vizdoc-multiscale-document-rendering.md).

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->

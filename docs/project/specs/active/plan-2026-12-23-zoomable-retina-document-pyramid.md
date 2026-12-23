# Feature: Zoomable Retina Multi-Resolution Document Pyramid

**Date:** 2026-12-23 (last updated 2026-12-23)

**Author:** fdu project

**Status:** Draft

## Overview

Large repositories contain Markdown specifications, architectural guides, structured
data, and multi-thousand-line source files that readers need to inspect across several
scales: as dense cards on a whole-repository contact sheet, as anchored hover previews,
as scrollable high-density overviews, and as full native reading views.
Current miniature rendering jumps directly from a whole-document fit strip (squeezing
hundreds of lines into a narrow thumbnail) to a full-size DOM document, relies on
separate ad hoc parsers per view, and redraws contact-sheet cards per frame without
bounded GPU caching.

This plan specifies a systematic, five-tier **Zoomable Retina Multi-Resolution Document
Pyramid** built on one semantic **Document Display List IR** (`doc-display-list/1`) and
a **physical-pixel Level-of-Detail (LOD) contract** (`physPx = cssFontPx * zoom * dpr`).
The pyramid unifies all visual tiers—from compact repository marks through mip-cached
contact-sheet atlases, whole-document fit ribbons, a virtualized scrollable and zoomable
`512 px` Retina tile mini-ribbon with zero line-sampling loss, and a full native DOM
reading view—within strict, measured browser frame-time, DOM-node, and GPU VRAM budgets.

Work proceeds in three phases with an explicit visual review gate before locking
production architecture:

1. **Phase 1 (Prototype and Visual Review Gate):** Build and benchmark the complete
   five-tier engine inside `explorations/code-viz-atlas/`, visually verify Retina
   captures across real small, medium, and 10,000+ line files, open the live prototype
   in the browser, and pause for user visual review.
2. **Phase 2 (Architecture Specification):** Incorporate Phase 1 visual feedback and
   empirical Chromium and WebKit measurements into a durable architecture specification
   pinning the IR wire format, physical-pixel LOD contract, memory and tile budgets, and
   ownership boundaries across `fdu-core`, browser clients, and `metabrowser`.
3. **Phase 3 (Production Implementation and Hardening):** Implement every visual,
   ergonomic, and performance improvement surfaced in Phases 1 and 2, harden Chromium
   and WebKit edge cases, expand structural contract tests, and prepare clean promotion
   modules.

## Goals

- **Continuous multi-scale document zoom (Tiers 0 to 4):** Present one coherent visual
  object across five magnification regimes—Mark (`< 28 px`), Contact-Sheet Thumbnail
  Atlas (`36–130 px`), Whole-Document Fit Ribbon (`130–200 px`), Virtualized Scrollable
  Zoomable Retina Mini-Ribbon (`180–460 px`), and Full Native DOM Reader
  (`>= 520 px`)—without blank voids, dropped regions, or abrupt structural jumps.
- **Single semantic Document Display List IR:** Parse each file once into an indexed,
  monotonic sequence of typed blocks carrying exact `[lineStart, lineEnd]` line spans
  and a prefix-sum height table, shared across Tiers 1 to 4 for `O(log B)` bidirectional
  scroll synchronization (`<= 0.5%` viewport alignment error) across Markdown, source
  code (Rust, Python, TypeScript, JavaScript, Lean 4), and structured data (JSON, JSONL,
  TOML, YAML).
- **Physical-pixel, independently customizable per-element LOD:** Express rendering
  thresholds in physical device pixels (`physPx = cssFontPx * zoom * dpr`) with smooth
  cross-fade ramps (`omit -> sketch -> crossfade -> text`) and independent resolution
  controls for document titles (H1), section headings (H2 and H3), YAML frontmatter
  metadata, tables, diagrams and images, prose paragraphs, and source code lines.
- **Measured, bounded browser resource consumption:** Respect the empirical Chromium and
  macOS WebKit cost model—eliminating quadratic CSS wrapping, bounding appended DOM text
  nodes to WebKit’s `65,536` UTF-16 code-unit threshold, avoiding `ctx.measureText()`
  binary searches and `ctx.font` churn inside Canvas2D loops, staying under browser
  single-canvas `16,384 px` device-pixel ceilings, and enforcing explicit GPU VRAM caps
  with deterministic LRU eviction.
- **Native ergonomics preserved at Tier 4:** Keep the full reading surface in native
  HTML and DOM so browser find-in-page, drag selection, copy, accessibility, and print
  continue to work; confine Canvas2D rendering strictly to sub-reading scales (Tiers 0
  to 3).
- **Incremental, always-working commits:** Land each passing milestone cleanly in Git
  history with verified tests and CI so no working visual piece is ever lost.

## Non-Goals

- Replacing native DOM source, Markdown, diff, or table views in `metabrowser` with a
  Canvas2D text editor.
- Adding runtime dependencies, crates, or build features to `fdu-core`, `fdu`, or
  `fdu-py` during Phase 1 prototyping.
  Phase 1 remains completely self-contained inside `explorations/code-viz-atlas/`.
- Reimplementing a browser HTML, LaTeX, or Mermaid layout engine inside Canvas2D;
  diagrams and figures render as structured architectural boxes (or cached snapshots
  when available) at Tiers 1 to 3 and native DOM at Tier 4.
- Putting machine-dependent wall-clock timing assertions into CI. CI enforces
  deterministic structural contract tests (bounded VRAM, bounded tile counts, bounded
  DOM nodes, monotonic line coverage, zero blank bands); timing benchmarks run locally
  on real hardware and are recorded alongside measurements.

## Background

### Present State in `explorations/code-viz-atlas/`

The standalone Deep Code and Lean Visualization Atlas on draft PR #502 already proves
several key ingredients:

- A lazily decompressed gzipped content archive (`#atlas-content-gz`, warmed via
  `requestIdleCallback` and `DecompressionStream("gzip")`) embeds 1,419 complete files
  up to 650 KiB each, including 5,623-line Markdown specifications and 10,571-line Rust
  modules (`scan.rs`, `index.rs`).
- Deliberate multi-level object expansion separates hover (`148 px` anchored Tall
  Long-Thumbnail), first-click pin (`is-pinned`), and thumbnail click (FLIP morph into a
  `94 vh` Full-Document Reader).
- `DOC_LOD_PRESETS` (`Retina Text`, `Ultra Micro`, `Editorial Sketch`) with `clipMicro`
  achieves 10/10 non-blank vertical bands and line-accurate minimap viewport alignment
  (`vpAlignErr: 0.001`) using `[data-ln-start]`/`[data-ln-end]` block tags.
- Prominent metadata surfaces in tooltip KPI strips (`.ht-kpis`), Reader headers
  (`.reader-kpi`), and color-coded YAML frontmatter strips (`.md-meta-strip`).

### Five Structural Ceilings to Solve

1. **Duplicate parsing across surfaces:** `atlas_data.py` (`_extract_doc_skeleton`),
   `atlas_views_c.js` (`parseRawDocLines`), and `atlas_app.js` (`renderFullMarkdownHtml`
   and `mountFullCodeViewer`) each parse files separately with different block models.
2. **Missing intermediate zoom scale (Tier 3):** A `134 px` whole-document minimap
   compresses roughly 25 lines per vertical band on a 5,600-line document.
   Readers cannot zoom smoothly into a scrollable `220–420 px` Retina ribbon to inspect
   every heading, table, figure, and code block across a long file without jumping all
   the way to dozens of full-size screens.
3. **Uncached contact-sheet redraws (Tier 1):** Plate 02 (`blueprint_wall`) draws cards
   directly each frame during pan and zoom.
   Scaling to 1,000+ detailed Retina cards requires mip-cached shared GPU texture
   atlases with idle rasterization and bounded VRAM.
4. **CSS-pixel LOD cutoffs:** Thresholds expressed in CSS pixels resolve differently on
   `1×` displays than on `2×` or `3×` Retina MacBooks, and binary cutoffs pop abruptly
   instead of cross-fading smoothly across magnification.
5. **Large-file DOM scaling at Tier 4:** `mountFullCodeViewer` inserts `<tr>` nodes via
   500-line HTML chunks without WebKit text-node bounding (`TEXT_NODE_MAX_LENGTH`), and
   `renderFullMarkdownHtml` mounts all blocks eagerly without `content-visibility: auto`
   deferred layout.

### Empirical Browser Rendering Physics

The design adopts the measured browser cost model recorded in `metabrowser`’s
`docs/arch-large-content-rendering.md`:

- **I/O is not the bottleneck:** Reading 8 MiB locally takes `4.6 ms`; browser layout,
  DOM node count, and GPU backing-store memory are the real ceilings.
- **CSS wrapping one long run is quadratic:** Wrapping a single unwrapped run grows
  roughly `3.9×` per doubling (`43 ms` at 32 KiB, `2.17 s` at 256 KiB, `33.3 s` at 1
  MiB). Natural-line `<pre>` surfaces avoid this path completely.
- **WebKit text-node layout ceiling:** WebKit lays out a single multi-megabyte text node
  `2.5–4.5×` slower than nodes split at `TEXT_NODE_MAX_LENGTH = 65,536` UTF-16 code
  units (its HTML parser’s natural chunk size), while copy, selection, and find work
  seamlessly across adjacent text nodes.
- **Syntax highlighting spends DOM spans and main-thread time:** Highlight.js over 512
  KiB to 2 MiB emits `50,900` to `681,500` `<span>` nodes (`340 ms` to `4.45 s`).
  Bounding highlighted prefixes and degrading uniformly protects responsiveness.
- **Deferred layout via `content-visibility: auto`:** Grouping rendered DOM blocks into
  roughly `128`-line chunks with explicit `contain-intrinsic-size` reduces 1 MiB first
  paint from `633 ms` to `50 ms` and holds scroll-to-middle on 8 MiB to `105 ms` while
  keeping native find, selection, and print.
- **Canvas2D height and VRAM ceilings:** Single canvases clamp near `16,384–32,767`
  device pixels (`~5,460 CSS px` at `3×` DPR), and raw per-file Retina canvases multiply
  VRAM by `dpr²` (1,000 live `150 × 260 px` canvases at `2×` DPR consume roughly
  `624 MiB` of GPU memory).
  Fixed-size virtualized tiles and shared LRU texture atlases eliminate both ceilings.

## Design

### Approach

Build a single-parse, five-tier visual pyramid where every tier reads from the same
**Document Display List IR** and evaluates visibility through one **Physical-Pixel LOD
Contract**:

```text
Raw File Text / fdu.graph/1 Summary
        │
        ▼ (lazy single parse, LRU cached by fileId + contentHash)
Document Display List IR  (doc-display-list/1)
  ├─ meta: frontmatter KPIs, counts, alerts
  ├─ blocks[]: monotonic typed blocks [l0, l1]
  └─ lineIndex: Float32Array prefix sums for O(log B) line <-> Y mapping
        │
        ├──► Tier 0 (< 28 px)    : Main canvas OKLCH swatch / glyph
        ├──► Tier 1 (36–130 px)  : Mip-cached GPU Texture Atlas (OffscreenCanvas)
        ├──► Tier 2 (130–200 px) : Whole-Doc Fit Ribbon (tooltip & overview rail)
        ├──► Tier 3 (180–460 px) : Virtualized 512 px Retina Tile Mini-Ribbon
        └──► Tier 4 (>= 520 px)  : Native DOM Reader (content-visibility + bounded nodes)
```

### The Five-Tier Magnification Pyramid

| Tier | Width / Scale | Surface | Caching and Memory Strategy | Target Frame Budget | Primary Role |
| --- | --- | --- | --- | --- | --- |
| **Tier 0** | `< 28 px` | Main Plate Canvas2D | Stateless draw; zero texture allocation | `< 0.5 ms` total | Whole-repo glyphs, strata bricks, scatter marks |
| **Tier 1** | `36–130 px` | Shared GPU Texture Atlas (`OffscreenCanvas` / `<canvas>`) | Discrete mip steps (`1×`, `1.5×`, `2.25×`, `3.5×`); idle-budgeted raster (`<= 6 ms`/frame); LRU cap `<= 64 MiB` | `~0.5–1.5 ms` blit for 200+ visible cards | Plate 02 contact sheet and zoomable architectural cards |
| **Tier 2** | `130–200 px` | Cached Offscreen Bitmap + Viewport Overlay | Monotonic full-document fit ribbon keyed by `(fileId, w, h, lodHash, theme)`; LRU cap `<= 8 MiB` | `3–6 ms` cold raster; `< 0.4 ms` scroll overlay | Anchored hover preview and Reader overview rail |
| **Tier 3** | `180–460 px` | Virtualized `512 px` Retina Tile Strip | Fixed `512 CSS px` tiles (`<= 1,536` device px at `3×` DPR); LRU `<= 16` tiles (`<= 24 MiB` VRAM); `1` overscan tile each side; geometric zoom buckets (`1.2×` step) | `2–5 ms` cold tile; `< 0.5 ms` cached scroll and pinch preview | Lossless scrollable, zoomable document ribbon (`0.15× -> 0.75×`) showing every heading, table, figure, and line |
| **Tier 4** | `>= 520 px` | Native HTML DOM | Markdown grouped in `~128`-line `content-visibility: auto` sections (`contain-intrinsic-size`); code uses single gutter + `TEXT_NODE_MAX_LENGTH = 65,536` + uniform syntax-highlight ceiling | `< 50 ms` first paint; native 60 fps scroll | Full reading, `⌘F` find-in-page, selection, copy, and print |

### Document Display List IR (`doc-display-list/1`)

Each inspected file compiles lazily once into an immutable in-memory IR object cached in
an LRU map (`MAX_IR_ENTRIES = 64`). When full file text has not yet been decompressed,
the builder synthesizes a compatible coarse IR from the pre-extracted `f.doc`, `f.syms`,
or `f.dat` payload and transparently upgrades it once full text arrives.

- **`meta`**:
  `{ fileId, path, kind ("doc" | "code" | "data"), ft, totalLines, byteLen, frontmatter: [{ key, value, tone }], stats: { headings, tables, codeBlocks, images, symbols, alerts } }`.
- **`blocks[]`**: Monotonic, non-overlapping entries sorted by `l0`:
  - Common fields: `{ kind, l0, l1, weight, baseH }`.
  - Document kinds: `fm` (YAML frontmatter key-value strip), `h1`, `h2`, `h3`, `h4`,
    `para` (cleaned line array for lossless Tier 3 rendering), `list`, `quote`, `table`
    (header cells, column count, and row cell arrays), `code_fence` (language + raw
    lines), `diagram` / `image` (alt text, caption, or Mermaid kind), `hr`.
  - Code and data kinds: `code_run` (compact line slices carrying indentation offsets,
    semantic syntax tint codes, and landmark declaration flags for `struct`, `trait`,
    `enum`, `fn`, `class`, `theorem`, `axiom`, `sorry`), `data_section`, `data_kv`.
- **`lineIndex`**: `Float32Array` prefix sums of cumulative base height at each block
  boundary, supporting `O(log B)` bidirectional queries `lineToY(line, zoom)` and
  `yToLine(y, zoom)` across Tiers 2, 3, and 4.

### Physical-Pixel Per-Element LOD Contract

Thresholds are defined in **physical device pixels** rather than CSS pixels:

```text
physPx = cssFontPx * zoom * dpr
```

Each element class (`title`, `heading`, `frontmatter`, `table`, `diagram`, `prose`,
`code`, `codeLandmark`) specifies two physical-pixel thresholds—`sketchPhysPx` and
`textPhysPx`—plus a shared transition ramp `rampPhysPx` (default `1.5 physPx`):

- `physPx < sketchPhysPx`: omit (or collapse into parent density wash).
- `sketchPhysPx <= physPx < textPhysPx`: render a proportional architectural wireframe
  (heading rule, table grid, diagram frame, indented code bar, or subtle prose stroke).
- `textPhysPx <= physPx < textPhysPx + rampPhysPx`: linear cross-fade blending the
  sketch out (`1 -> 0`) while real Retina micro-text fades in (`0 -> 1`), avoiding
  visual popping during continuous zoom.
- `physPx >= textPhysPx + rampPhysPx`: render crisp Retina micro-text at full ink.

| Element Class | Default `sketchPhysPx` | Default `textPhysPx` (`Retina Text`) | Effective CSS px at `2×` DPR | Effective CSS px at `3×` DPR | `Ultra Micro` `textPhysPx` | `Editorial Sketch` `textPhysPx` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `title` (H1) | `1.5` | `3.6` | `1.8 px` | `1.2 px` | `2.8` | `6.8` |
| `frontmatter` | `1.8` | `4.0` | `2.0 px` | `1.3 px` | `3.2` | `9.0` |
| `heading` (H2/H3) | `1.6` | `4.0` | `2.0 px` | `1.3 px` | `3.2` | `6.4` |
| `codeLandmark` | `1.6` | `3.8` | `1.9 px` | `1.3 px` | `3.0` | `7.2` |
| `table` (cells) | `2.0` (grid) | `4.2` | `2.1 px` | `1.4 px` | `3.4` | `9.6` |
| `diagram` (caption) | `4.0` (box) | `4.6` | `2.3 px` | `1.5 px` | `3.8` | `10.0` |
| `prose` | `1.6` | `4.4` | `2.2 px` | `1.5 px` | `3.4` | `11.6` |
| `code` (body lines) | `1.6` | `4.4` | `2.2 px` | `1.5 px` | `3.4` | `9.6` |

All thresholds remain independently editable in the Phase 1 interactive **LOD and
Performance Inspector** so visual tuning on actual Retina screens informs the final
Phase 2 defaults.

### Hot-Path Canvas2D and Memory Discipline

- **Font-state batching:** Within every tile or card raster pass, bucket text draws by a
  compact style key (`font`, `fillStyle`) so `ctx.font` assignments drop from `O(lines)`
  (hundreds per tile) to `O(elementClasses)` (under 10 per tile).
- **Calibrated O(1) character clipping:** Measure average single-character advance once
  per `(fontFamily, weight)` after `document.fonts.ready` and clip micro-text in `O(1)`
  (`clipMicro`) with zero `ctx.measureText()` calls in inner render loops.
- **Geometric zoom bucketing with instant transform preview:** Quantize Tier 1 and Tier
  3 raster cache keys onto geometric steps (`zoomBucket = round(log(zoom) / log(1.2))`).
  During wheel or slider zoom, immediately blit the nearest cached bucket scaled to the
  exact fractional zoom, then rasterize visible target-bucket tiles on the next frame
  within a `6 ms` per-frame budget.
- **Explicit VRAM accounting and WebKit surface release:** A central `PyramidBudget`
  registry tracks allocated pixels (`bytes = width * height * 4`), enforces
  `MAX_ATLAS_VRAM_BYTES = 64 MiB`, `MAX_TILE_VRAM_BYTES = 24 MiB`, and
  `MAX_FIT_VRAM_BYTES = 8 MiB`, evicts LRU entries deterministically, and zeroes
  `canvas.width = canvas.height = 0` on release so WebKit and Chromium reclaim GPU
  backing stores promptly.
- **Strict Tier 3 tile dimensions:** Each Tier 3 tile is `512 CSS px` tall (`1,024`
  device px at `2×` DPR, `1,536` device px at `3×` DPR)—an order of magnitude below the
  `16,384 px` browser Canvas2D ceiling regardless of document length.

### Components

Phase 1 (self-contained in `explorations/code-viz-atlas/`):

- **`doc_pyramid.js` (new):** Implements `buildDocumentIR`, `PhysicalLodModel`,
  `PyramidBudget`, `Tier1AtlasCache`, `Tier2FitRibbon`, `Tier3TileRibbon`, and live
  telemetry counters (`rasterMs`, `tileHits`, `tileMisses`, `atlasBytes`, `tileBytes`,
  `irCount`).
- **`atlas_views_c.js`:** Routes Plate 02 (`blueprint_wall`) miniature cards through
  `Tier1AtlasCache` (with progressive idle refill and smooth mip blitting) and routes
  `drawLongThumbnail` through `Tier2FitRibbon` so every tooltip and minimap uses the
  shared IR and physical-pixel LOD model.
- **`atlas_app.js` and `atlas.css`:**
  - Upgrades the Reader’s left rail to support seamless switching and zooming between
    **Tier 2 (Fit Whole Doc)** and **Tier 3 (Virtualized Scrollable Retina Ribbon,
    `0.15×` to `0.75×` zoom)** with synchronized viewport highlight, drag scrubbing,
    wheel zoom, and click-to-jump.
  - Adds a lightweight collapsible **LOD and Perf Inspector** drawer (per-element
    `physPx` sliders, preset chooser, DPR readout, and live tile/atlas/VRAM telemetry).
  - Upgrades Tier 4 full DOM rendering with `~128`-line `content-visibility: auto`
    Markdown section wrappers (`contain-intrinsic-size`) and bounded text-node code
    surfaces (`TEXT_NODE_MAX_LENGTH = 65,536`, uniform syntax-highlight prefix cap at
    `256 KiB`).
- **`build_atlas.py` and `test_atlas.py`:** Bundles `doc_pyramid.js` into the standalone
  offline HTML output and adds structural contract checks for the pyramid module.

Phase 2 (durable specification):

- **`docs/project/architecture/document-pyramid-architecture.md` (new):** Authoritative
  architecture document produced via `tbd shortcut new-architecture-doc` once Phase 1
  visual review and empirical measurements complete.

Phase 3 (production hardening and promotion):

- Refinements to `doc_pyramid.js` and Tier 1–4 integration based on Phase 1 review and
  Phase 2 architecture decisions, optional Worker / `OffscreenCanvas` offloading if
  measured worthwhile, macOS WebKit parity verification, and cleanly factored module
  interfaces ready for promotion into `fdu` or `metabrowser`.

### API Changes

- **Phase 1:** No public Rust, Python, or CLI API changes in `fdu-core`, `fdu`, or
  `fdu-py`. All interfaces live under `window.DocPyramid` inside
  `explorations/code-viz-atlas/`:
  - `DocPyramid.buildIR(fileRecord, rawText)`
  - `DocPyramid.createLodModel(presetOrOverrides, dpr)`
  - `DocPyramid.createBudget(limits)`
  - `DocPyramid.createTier1Atlas(budget, opts)`
  - `DocPyramid.renderTier2Fit(canvas, ir, pal, lod, opts)`
  - `DocPyramid.mountTier3Ribbon(container, opts)` ->
    `{ setDocument, setZoom, setLod, setViewportLines, destroy, getTelemetry }`
  - `DocPyramid.getTelemetry()`
- **Phase 2 and 3:** Any future `fdu-core` or `metabrowser` wire contract for server- or
  engine-emitted `doc-display-list/1` IR is specified in Phase 2 before any core crate
  changes are proposed.

## Implementation Plan

### Phase 1: Full Five-Tier Prototype and Visual Review Gate

Build the complete interactive prototype inside `explorations/code-viz-atlas/`, verify
it empirically and visually, commit every working step cleanly, and pause for user
visual review.

- [ ] **1.1 Core IR, Physical-Pixel LOD, and VRAM Budget (`doc_pyramid.js`):** Implement
  `buildDocumentIR` (Markdown, code, and structured data with monotonic `[l0, l1]`
  blocks and `Float32Array` `lineIndex`), `PhysicalLodModel` (`physPx` thresholds +
  `1.5 physPx` cross-fade + presets), calibrated font-metric O(1) `clipMicro`,
  font-batched raster helpers, and `PyramidBudget` LRU accounting.
  Add unit and contract tests; commit passing milestone.
- [ ] **1.2 Tier 1 Mip-Cached Contact-Sheet Atlas and Tier 2 Fit Ribbon:** Implement
  `Tier1AtlasCache` (shared GPU atlas pages, geometric mip steps, `<= 6 ms` idle
  rasterization slices, `<= 64 MiB` VRAM cap) wired into Plate 02 (`blueprint_wall`),
  and `Tier2FitRibbon` backing `drawLongThumbnail` in anchored tooltips and Reader
  overview mode. Verify visually in headless Chrome; commit passing milestone.
- [ ] **1.3 Tier 3 Virtualized `512 px` Scrollable Zoomable Retina Mini-Ribbon and Tier
  4 DOM Upgrades:** Implement `Tier3TileRibbon` inside the Reader’s left pane
  (`0.15× -> 0.75×` zoom, seamless Fit ↔ Zoomable Ribbon toggle, geometric zoom buckets
  with instant transform preview, `<= 16`-tile LRU cache, bidirectional `O(log B)` line
  sync with Tier 4). Upgrade Tier 4 Markdown sections with `content-visibility: auto` +
  `contain-intrinsic-size` and Tier 4 code surfaces with `TEXT_NODE_MAX_LENGTH = 65,536`
  and uniform syntax-highlight ceiling.
  Add the collapsible **LOD and Perf Inspector** drawer.
  Commit passing milestone.
- [ ] **1.4 Retina Benchmark Pass, Visual Inspection, and User Visual Review Gate:** Run
  headless Chrome benchmarks at `1×`, `2×`, and `3×` DPR across small (`~40 L`), medium
  (`~300 L` with tables and frontmatter), huge Markdown (`5,623 L`), huge Rust
  (`10,571 L` `index.rs`), and structured JSON/TOML files; inspect all Retina PNG
  captures visually; verify `test_atlas.py`, `make docs-format-check`, and CI green;
  open the built atlas in the user’s default browser; **pause for user visual review
  before starting Phase 2**.

### Phase 2: Durable Architecture Specification

Translate Phase 1’s validated visual choices and measured Chromium and WebKit telemetry
into a formal architecture specification.

- [ ] **2.1 Cross-Engine Measurements (Chromium and macOS WebKit):** Record comparative
  measurements on real hardware across Chromium and macOS WebKit (Safari / WKWebView)
  for IR parse time, Tier 1 atlas pan/zoom frame times, Tier 3 cold and cached tile
  rasterization, peak GPU VRAM, and Tier 4 first-paint and scroll costs on 5k–10k+ line
  files.
- [ ] **2.2 Author `docs/project/architecture/document-pyramid-architecture.md`:** Use
  `tbd shortcut new-architecture-doc` to pin the `doc-display-list/1` wire schema,
  physical-pixel LOD contract defaults refined from user review, VRAM and DOM ceilings
  with their measurements, WebKit fallback rules, and clean ownership boundaries across
  `fdu-core`, browser JS, and `metabrowser`. Record any unresolved design choices as
  explicit `tbd` decision beads.

### Phase 3: Production-Grade Implementation and Hardening

Implement all visual, UX, and performance improvements identified by Phase 1 review and
locked in Phase 2, then harden for promotion.

- [ ] **3.1 Visual and Ergonomic Refinements from Phase 1 Review:** Apply every
  threshold, typography, layout, interaction, and theme adjustment agreed during visual
  review and documented in Phase 2.
- [ ] **3.2 Performance Hardening and Optional Off-Main-Thread Rasterization:** Evaluate
  Phase 1 and 2 telemetry; if IR parsing or cold tile rasterization exceeds `8 ms` on
  target hardware, add a bounded Web Worker / `OffscreenCanvas` pipeline with graceful
  main-thread fallback for WebKit font parity.
  Verify zero memory leaks across 100+ file open/close and zoom cycles.
- [ ] **3.3 Comprehensive Contract Test Suite and Promotion Packaging:** Lock
  deterministic structural tests (IR coverage, LOD monotonicity, VRAM/tile budget
  enforcement, line-sync accuracy, zero blank bands, WebKit bounded text nodes) and
  factor `doc_pyramid.js` + CSS design tokens cleanly so `fdu` or `metabrowser` can
  adopt the pyramid without pulling atlas-specific plate code.

## Testing Strategy

### Deterministic Structural Contract Tests (CI)

- **IR integrity:** Every line `1..N` in small, medium, and 10k-line Markdown, Rust,
  Lean 4, and JSON/TOML fixtures is accounted for monotonically by `blocks[]`;
  `yToLine(lineToY(L, z), z)` stays within `+-1` line across zoom scales.
- **Physical-pixel LOD contract:** Verify `physPx = cssFontPx * zoom * dpr` produces
  monotonic transitions (`omit -> sketch -> crossfade -> text`) independently for each
  element class, and respects `1×`, `2×`, and `3×` DPR scaling.
- **VRAM and tile ceilings:** Assert `PyramidBudget` never exceeds
  `MAX_ATLAS_VRAM_BYTES`, `MAX_TILE_VRAM_BYTES`, or `MAX_FIT_VRAM_BYTES` across
  synthetic churn; assert evicted canvases have `width === 0 && height === 0`; assert no
  Tier 3 tile exceeds `512 * dpr` device px height.
- **Tier 4 DOM bounds:** Assert code view splits appended text nodes at `<= 65,536`
  UTF-16 code units, disables per-line regex/span highlighting uniformly above
  `SYNTAX_HIGHLIGHT_MAX_BYTES`, and tags every Markdown section with `data-ln-start`,
  `data-ln-end`, and `content-visibility: auto`.
- **Repository hygiene:**
  `python3 -m unittest discover -s explorations/code-viz-atlas -p 'test_*.py'`,
  `make atomic-writes`, `make docs-format-check`, `make portability`, and
  `make supply-chain`.

### Local Hardware Benchmarks and Visual Verification

- Headless Chrome CDP verification harness (`dpr = 1`, `2`, `3`) capturing Retina PNG
  screenshots and logging:
  - Plate 02 pan/zoom frame time (`ms`) and Tier 1 atlas hit rate (`%`),
  - Tier 2 tooltip raster time (`ms`) and non-blank vertical band count (`10/10`),
  - Tier 3 cold/warm tile raster time (`ms`), tile count, and peak VRAM (`MiB`),
  - Tier 2/3 ↔ Tier 4 viewport indicator alignment error (`<= 0.005`),
  - Tier 4 first-paint and scroll smoothness on `5,623 L` Markdown and `10,571 L` Rust.
- Visual inspection of every captured Retina screenshot before user handoff.
- macOS WebKit verification in Phases 2 and 3 (confirming `OffscreenCanvas` fallback,
  GPU backing-store reclamation, and `TEXT_NODE_MAX_LENGTH` layout speed).

## Rollout Plan

- **Commit-as-we-go checkpoints:** Every sub-step (1.1, 1.2, 1.3, 1.4, and each Phase 2
  and 3 step) lands as a self-contained, test-verified commit pushed to Git so
  functioning visuals are never put at risk.
- **PR boundaries:**
  - **Draft PR #502 (`feat/exploration-deep-code-viz-atlas`):** Holds this plan spec and
    Phase 1 prototype commits through the user visual review gate, staying isolated
    under `docs/project/specs/active/` and `explorations/code-viz-atlas/`.
  - **Follow-on PR(s) (separate or stacked after visual review):** Phase 2 architecture
    specification and Phase 3 production hardening and promotion modules, scoped once
    visual review confirms which capabilities graduate into `fdu` or `metabrowser`.

## Open Questions

1. **Default Reader left-rail mode:** Should the Reader open in Tier 2 (Fit Whole Doc)
   with an immediate zoom gesture into Tier 3 (Scrollable Retina Ribbon), or open in
   Tier 3 at an auto-fit zoom that smoothly zooms in on wheel/pinch?
   Phase 1 prototypes both behind an instant toggle so visual review settles the default
   from direct feel.
2. **Retina micro-text floor by element and typeface:** What exact `textPhysPx`
   thresholds feel cleanest on `2×` and `3×` macOS Retina displays for `PT Serif` body
   text versus `Source Sans 3` headings versus monospace code?
   Phase 1’s live LOD sliders let the user tune and pick exact values empirically.
3. **Main-thread time slicing versus Web Worker `OffscreenCanvas`:** Does main-thread
   `<= 6 ms` idle slicing already keep 60 fps on 10k-line files, or does a Worker pool
   justify its serialization and Safari webfont-loading complexity?
   Decided strictly by Phase 1 and 2 measurements.
4. **Long-term IR production site:** For promoted `fdu` or `metabrowser` views, should
   `doc-display-list/1` be optionally emitted by `fdu-core` or the `metabrowser` server
   so Tier 1 and Tier 2 previews avoid transferring raw file bodies, while retaining a
   browser JS parser for offline bundles?
   Locked in Phase 2.

## References

- [Visual Design Principles](../../../explorations/code-viz-atlas/design-principles.md)
- [Deep Code and Lean Visualization Atlas README](../../../explorations/code-viz-atlas/README.md)
- [fdu Design Principles](../../architecture/fdu-design-principles.md)
- [fdu Output Design](../../architecture/fdu-output-design.md)
- `metabrowser` `docs/arch-large-content-rendering.md` (sibling repository standard for
  Chromium and WebKit large-content rendering bounds)
- Draft PR #502 (`feat/exploration-deep-code-viz-atlas`)

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->

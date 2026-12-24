# Visual Design Principles for Codebase and Lean Visualization

A working set of design principles developed for the Deep Code and Lean Visualization
Atlas (and future `fdu` and `metabrowser` visual lenses).
Every plate, miniature thumbnail, control, and tooltip in this exploration upholds these
seven invariants.

## 1. Zoomability Into Actual Content

Wherever information exists beneath a visual mark, the reader must be able to zoom
deeper without losing spatial orientation:

- **Deliberate Multi-Level Object Expansion:** Zooming into a file should feel like
  expanding the same object across three continuous levels of granularity, never like an
  accidental modal triggered by pointer hover:
  - *Level 1 (Plate Mark):* Miniature card, glyph, band, or brick in full-repo context.
  - *Level 2 (Anchored Peek and Pin):* Hovering opens an anchored tooltip with a
    high-fidelity **Tall Long-Thumbnail** (real `PT Serif` headings, opening prose,
    landmark declarations, and schema keys).
    Clicking a file mark pins the tooltip so the pointer can travel freely; hovering the
    thumbnail previews expansion without auto-opening a modal.
  - *Level 3 (Continuous FLIP Expansion to Full Content):* Clicking the thumbnail
    document (or clicking a pinned mark a second time) spatially expands that thumbnail
    via a FLIP morph into a near-full-height (`94 vh`) **Full-Document Reader** showing
    the complete syntax-highlighted source file, rendered Markdown prose (with tables,
    lists, frontmatter, and code fences), or structured data, flanked by the same
    thumbnail as a synchronized scroll minimap on the left and clickable outline and
    dependency navigation on the right.
- **Vector Plate Zoom and Pan:** Every visualization stage supports live vector zoom
  (`1× → 4×` via `+`/`−` controls or `⌘/Ctrl + Wheel`) and drag-to-pan so dense
  miniature objects re-render crisply at native Retina resolution instead of pixelating.
- **Multi-Granularity Structural Drill:** Architectural views support moving from System
  Zones to Subsystem Modules to Individual Files to actual lines and declarations.

## 2. Prominence Is Proportional

Visual weight—size, contrast, stroke width, font weight, and color saturation—must scale
strictly with structural significance:

- **Typographic Hierarchy Inside Thumbnails:** Even at miniature scales, H1 headings
  dominate in bold dark `PT Serif`, H2 headings sit clearly subordinate below H1, H3
  subheadings below H2, and paragraph body lines or code blocks recede into quiet
  low-contrast archival washes (`--code-bg`, whisper-light ink) rather than dark boxes
  that compete with titles.
- **Structural Spine Over Noise in Code:** Primary declarations (`struct`, `trait`,
  `enum`, `class`, `theorem`, `axiom`, `sorry`) receive full ink and inline landmark
  text while internal helper lines recede.
- **Chroma Discipline:** Saturated color is reserved for meaningful distinctions such as
  file-type identity, architectural hubs, active focus sightlines, and alerts (`sorry`,
  SCC cycles). Passive framing, borders, and zero-edge periphery stay neutral.

## 3. Visibility

If two visual encodings are possible and one communicates more real information
immediately without overwhelming the eye, prefer the higher-information encoding—subject
to Principle 2 (**Prominence Is Proportional**):

- **Self-Explaining Overview:** Surface the repository’s live file-type distribution bar
  and top family legend at rest so the color language requires no guesswork.
- **Customizable Level-of-Detail (LOD) Micro-Rendering:** Do not hardcode a single
  cutoff where text turns into gray bars.
  Expose independent resolution thresholds (`DOC_LOD_PRESETS`: `Retina Text`,
  `Ultra Micro`, `Editorial Sketch`) controlling when titles (`minTitlePx`), section
  headings (`minHeadingPx`), body prose (`minBodyPx`), table headers and cells
  (`minTableTextPx`), inline figures and diagrams (`minImageBoxPx`), and code lines
  (`minCodeTextPx`) resolve as real Retina micro-text (down to `2.0–2.6 px` CSS using
  O(1) character clipping) versus clean sketch wireframes.
  Pack vertical minimaps monotonically across the full line span with zero blank voids
  and synchronize the viewport indicator against actual rendered source line ranges.
- **Prominent Key Metadata:** Surface high-signal metadata fields—lines, symbol counts,
  direct coupling, blast radius, cycle or `sorry` alerts, and key YAML frontmatter
  fields (`status`, `verdict`, `outcome`, `date`, `bead`, `regime`)—in structured KPI
  strips at the top of tooltips and document headers rather than burying them in prose.
- **Honest Whole-Repo Accounting:** Never silently drop or randomly cap files.
  Account for every active file—including zero-edge docs and data—through structured
  strips, lagoons, or satellite halos.

## 4. Stable Item and Enclosing-Region Anchoring

Borrowed from `metabrowser`’s “A Tooltip Holds Still” invariant:

- **Never anchor tooltips to raw mouse coordinates.** Small 1–2 px pointer movements
  inside an item must produce `0.00 px` tooltip movement.
- **Anchor to Compact Enclosing Regions:** When hovering inside a reasonably sized
  enclosing box (a System Bay, Subsystem X-Ray Card, IC Package, or Enclave), dock the
  tooltip stably outside that container so sweeping across sibling items updates the
  preview in place without jiggling or obscuring the region under inspection.
  For centered radial diagrams (such as the iTOL radial tree), dock stably in the
  opposite outer margin outside the rings so inner chords and hovered wedges remain
  unobstructed.
- **Pointer-Exclusion Invariant:** A tooltip must never appear under the mouse pointer.
  Pass pointer coordinates solely as a forbidden-overlap check (never as an anchor
  position): if an enclosing box or horizontal strip cannot place the tooltip cleanly
  outside both the region and the pointer within the viewport, fall back to direct item
  anchoring or a fixed opposite viewport-edge dock rather than clamping inward onto the
  cursor.
- **Interactive Hover Bridge:** Keep anchored tooltips reachable (`pointer-events: auto`
  with a short departure grace window) so the reader can glide onto the docked tooltip
  to zoom its thumbnail or follow dependency links.

## 5. Restrained Motion and Identity-Preserving Hover

Borrowed from `metabrowser`’s motion and data-mark hover system
(`--transition-fast: 150ms ease`, `--motion-reveal: 180ms cubic-bezier(0.2, 0, 0, 1)`,
`--viz-data-mark-hover-filter`):

- **Never Recolor an Item’s Identity Hue on Hover:** Hovering a green, copper, yellow,
  or violet data mark must never turn it into generic blue.
  Preserve the item’s natural hue and express hover focus by scaling larger, deepening
  its own hue (Light theme) or lifting its own hue (Dark theme), and framing it with a
  crisp high-contrast outline ring.
- **Restrained Transitions:** Tooltip fades, anchor glides, popover reveals, theme
  changes, and Canvas2D hover sightlines cross-dissolve smoothly in `150–180 ms` and
  respect `prefers-reduced-motion`.

## 6. Typography and Architectural Geometry

- **Faces (Metabrowser “Serif Is for Documents” Rule):** `Source Sans 3 Variable` (with
  `tabular-nums` for numbers) for all data information, telemetry, metrics, UI chrome,
  chrome prose, tooltips, tables, labels, badges, and filenames or paths; `PT Serif`
  (with `KPress Quotes`) strictly for rendered repository document text (prose and
  document headings inside Markdown previews and readers) and, where appropriate,
  editorial titles (page and plate titles); system monospace (`ui-monospace`, `SF Mono`,
  `Menlo`) for source code and structured data text.
- **Corners:** Square architectural frames (`0 px` radius) for plates, enclosures,
  cards, bays, tooltips, modals, and document pages; rounded corners reserved for
  semantic shapes (`999 px` toggleable filter pills, `3 px` compact tags and buttons).
- **CSS-Colocated Design System Documentation:** Document token semantics, surface
  roles, border-radius rules, motion curves, and color-channel meanings directly in
  comments beside the CSS custom properties and rules in `atlas.css` so the stylesheet
  serves as the live source of truth rather than drifting from external prose.

## 7. Unified OKLCH UI and File-Type Color System

Mapped directly from `metabrowser`’s `color_oklch.py`, `recommended-file-types.toml`
(`file-type-registry-v5`), and `styles.css`:

- **Light and Dark Theme Parity:** Every file-type family uses its gamut-clamped
  `LIGHT_THEME` and `DARK_THEME` OKLCH band color (for example, Rust copper, Python
  blue, TypeScript yellow, Lean royal blue, Markdown blue, Runbook green, JSON teal,
  TOML sienna, YAML red-orange, JSONL emerald).
- **Consistent Semantic Scales:** Highlight.js syntax colors (`--color-syntax-*`) for
  declarations and source highlighting, the six-stop neutral-to-amber File-Age ramp for
  git recency, and `--status-*` tokens for cycles, `sorry` blocks, and verification
  states.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->

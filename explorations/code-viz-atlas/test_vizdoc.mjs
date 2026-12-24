// Deterministic structural contract tests for VizDoc (explorations/code-viz-atlas/vizdoc.js).
// Zero DOM or AtlasViews globals required — verifies standalone extraction readiness.

import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "../..");
const require = createRequire(import.meta.url);
const VizDoc = require("./vizdoc.js");

test("VizDoc exports clean standalone API without host globals", () => {
  assert.equal(VizDoc.SCHEMA_VERSION, "vizdoc-ir/1");
  assert.equal(VizDoc.TEXT_NODE_MAX_LENGTH, 65536);
  assert.equal(VizDoc.TILE_CSS_HEIGHT, 512);
  assert.equal(typeof VizDoc.buildDisplayList, "function");
  assert.equal(typeof VizDoc.createLodPolicy, "function");
  assert.equal(typeof VizDoc.createSurfaceBudget, "function");
  assert.equal(typeof VizDoc.createRegistry, "function");
  assert.equal(typeof VizDoc.splitTextChunks, "function");
  assert.equal(typeof VizDoc.groupMarkdownSections, "function");
});

test("LodPolicy enforces monotonic physical-pixel transitions and DPR scaling", () => {
  const p2 = VizDoc.createLodPolicy("retina", 2);
  const p1 = VizDoc.createLodPolicy("retina", 1);
  const p3 = VizDoc.createLodPolicy("retina", 3);

  // Same CSS size (2.2 px) resolves differently by DPR:
  // 1x -> 2.2 physPx (sketch), 2x -> 4.4 physPx (blend start), 3x -> 6.6 physPx (full text)
  assert.equal(p1.resolve("prose", 2.2, 1).mode, "sketch");
  assert.equal(p2.resolve("prose", 2.2, 1).mode, "blend");
  assert.equal(p3.resolve("prose", 2.2, 1).mode, "text");

  // Monotonic progression across zoom sweep for every element class
  const order = { omit: 0, sketch: 1, blend: 2, text: 3 };
  for (const cls of VizDoc.ELEMENT_CLASSES) {
    let prevModeRank = -1;
    let prevAlpha = -1;
    for (let z = 0.05; z <= 4.0; z += 0.08) {
      const res = p2.resolve(cls, 2.0, z);
      assert.ok(order[res.mode] >= prevModeRank, `${cls} mode regressed at zoom ${z}`);
      assert.ok(res.textAlpha >= prevAlpha - 1e-9, `${cls} textAlpha regressed at zoom ${z}`);
      prevModeRank = order[res.mode];
      prevAlpha = res.textAlpha;
    }
    assert.equal(prevModeRank, 3, `${cls} never reached full text mode`);
  }

  // Per-element override updates hash and affects only that class
  const hBefore = p2.hash();
  const proseBefore = p2.resolve("prose", 3.0, 1).mode;
  p2.setRule("title", { textPhysPx: 10.0 });
  assert.notEqual(p2.hash(), hBefore);
  assert.equal(p2.resolve("title", 3.0, 1).mode, "sketch");
  assert.equal(p2.resolve("prose", 3.0, 1).mode, proseBefore);
});

test("DisplayList covers Markdown monotonically with frontmatter KPIs, tables, diagrams, and O(log B) line<->Y", () => {
  const sampleMd = [
    "---",
    "status: active",
    "verdict: kept",
    "date: 2026-12-23",
    "bead: fdu-3u4u",
    "---",
    "# VizDoc Architecture",
    "",
    "Opening overview paragraph line one.",
    "Opening overview paragraph line two.",
    "",
    "## Metrics Table",
    "| Scale | Width | Surface |",
    "| --- | ---: | --- |",
    "| L1 | 80px | CardAtlas |",
    "| L3 | 320px | TileRibbon |",
    "",
    "```mermaid",
    "flowchart LR",
    "  A --> B",
    "```",
    "",
    "```rust",
    "pub struct DisplayList {",
    "    pub total_lines: usize,",
    "}",
    "```",
    "",
    "- Bullet item one",
    "- Bullet item two",
    "> Blockquote line",
  ].join("\n");

  const dl = VizDoc.buildDisplayList({ id: "sample.md", kind: "doc", ft: "markdown" }, sampleMd);
  assert.equal(dl.schema, "vizdoc-ir/1");
  assert.equal(dl.complete, true);
  assert.equal(dl.totalLines, sampleMd.split("\n").length);

  // Check monotonic non-overlapping block spans covering lines 1..N
  assert.equal(dl.blocks[0].l0, 1);
  assert.equal(dl.blocks[dl.blocks.length - 1].l1, dl.totalLines);
  for (let i = 1; i < dl.blocks.length; i++) {
    assert.equal(dl.blocks[i].l0, dl.blocks[i - 1].l1 + 1, `gap or overlap at block ${i}`);
  }

  // Verify elevated metadata fields and block kinds
  const kinds = new Set(dl.blocks.map((b) => b.kind));
  for (const expected of ["fm", "h1", "h2", "para", "table", "diagram", "code_fence", "list", "quote"]) {
    assert.ok(kinds.has(expected), `missing expected block kind ${expected}`);
  }
  assert.ok(dl.meta.fields.some((f) => f.key === "status" && f.tone === "ok"));
  assert.ok(dl.meta.fields.some((f) => f.key === "bead" && f.tone === "accent"));

  // Round-trip accuracy of lineToY <-> yToLine across zooms
  for (const zoom of [0.2, 0.5, 1.0, 2.5]) {
    for (let ln = 1; ln <= dl.totalLines; ln++) {
      const y = dl.lineToY(ln, zoom);
      const back = dl.yToLine(y, zoom);
      assert.ok(Math.abs(back - ln) <= 1.01, `line round-trip drifted at ln=${ln}, zoom=${zoom}: got ${back}`);
    }
  }
});

test("DisplayList handles real large fdu Rust and Markdown files monotonically", () => {
  const rsPath = path.join(repoRoot, "crates/fdu-core/src/index.rs");
  const rsText = fs.readFileSync(rsPath, "utf8");
  const dl = VizDoc.buildDisplayList({ id: "index.rs", kind: "code", ft: "rust" }, rsText);

  assert.equal(dl.complete, true);
  assert.equal(dl.blocks[0].l0, 1);
  assert.equal(dl.blocks[dl.blocks.length - 1].l1, dl.totalLines);
  assert.ok(dl.meta.stats.symbols > 20, "expected landmark symbols extracted from index.rs");
  assert.ok(dl.totalLines > 5000, "expected index.rs to be a large multi-thousand-line file");

  // Block range query for a 512px tile returns only a small slice of blocks
  const [sIdx, eIdx] = dl.findBlockRangeForY(1024, 1536, 0.5);
  assert.ok(sIdx >= 0 && eIdx >= sIdx);
  assert.ok(eIdx - sIdx < 20, `tile slice too wide: ${eIdx - sIdx + 1} blocks`);

  // Markdown section grouping for real large plan spec
  const mdPath = path.join(repoRoot, "docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md");
  const mdText = fs.readFileSync(mdPath, "utf8");
  const mdDl = VizDoc.buildDisplayList({ id: "scanners.md", kind: "doc", ft: "markdown" }, mdText);
  const sections = VizDoc.groupMarkdownSections(mdDl, 128);
  assert.ok(sections.length >= 10);
  assert.equal(sections[0].l0, 1);
  assert.equal(sections[sections.length - 1].l1, mdDl.totalLines);
});

test("SurfaceBudget enforces strict VRAM ceilings and zeroes evicted canvas backing stores", () => {
  const budget = VizDoc.createSurfaceBudget({
    atlasBytes: 1024,
    tileBytes: 512,
    fitBytes: 256,
  });

  const evicted = [];
  const surfaces = [];
  for (let i = 0; i < 6; i++) {
    const mockCanvas = { width: 16, height: 4 }; // 256 bytes each
    surfaces.push(mockCanvas);
    const ok = budget.put("tile", `t${i}`, mockCanvas, 256, (k) => evicted.push(k));
    assert.equal(ok, true);
    assert.ok(budget.stats().tileBytes <= 512, "tile pool exceeded hard VRAM cap");
  }

  // Only the 2 most recent tiles (t4, t5) remain; t0..t3 were evicted and zeroed
  assert.equal(budget.stats().tileCount, 2);
  assert.deepEqual(evicted, ["t0", "t1", "t2", "t3"]);
  for (let i = 0; i < 4; i++) {
    assert.equal(surfaces[i].width, 0);
    assert.equal(surfaces[i].height, 0);
  }
  assert.equal(surfaces[4].width, 16);
  assert.equal(surfaces[5].width, 16);

  // Oversized single surface is refused and zeroed rather than blowing cap
  const giant = { width: 100, height: 100 };
  assert.equal(budget.put("fit", "giant", giant, 4096), false);
  assert.equal(giant.width, 0);
  assert.equal(budget.stats().fitBytes, 0);
});

test("splitTextChunks honors WebKit TEXT_NODE_MAX_LENGTH and preserves UTF-16 surrogate pairs", () => {
  const line = "let x = 42; // 🦀 Rust emoji surrogate pair\n";
  const big = line.repeat(2000); // ~88k UTF-16 code units
  const chunks = VizDoc.splitTextChunks(big, 65536);

  assert.ok(chunks.length >= 2);
  assert.equal(chunks.join(""), big);
  for (const ch of chunks) {
    assert.ok(ch.length <= 65536);
    assert.ok(ch.endsWith("\n"), "ordinary source should split cleanly on newline boundaries");
  }

  // Huge single line with emoji at boundary must not tear a surrogate pair
  const emojiLine = "🦀".repeat(1200); // 2,400 UTF-16 code units
  const eChunks = VizDoc.splitTextChunks(emojiLine, 1025);
  assert.equal(eChunks.join(""), emojiLine);
  for (const ch of eChunks) {
    assert.ok(ch.length <= 1025);
    const last = ch.charCodeAt(ch.length - 1);
    assert.ok(!(last >= 0xd800 && last <= 0xdbff), "split tore a UTF-16 high surrogate");
  }
});

test("DrawBatch reduces ctx.font state switches across batched micro-text lines", () => {
  const batch = VizDoc.createDrawBatch();
  for (let i = 0; i < 200; i++) {
    const style = i % 3;
    batch.push(
      style === 0 ? "700 6px serif" : "400 3.2px serif",
      style === 0 ? "#111" : "#444",
      1,
      "middle",
      "left",
      `line ${i}`,
      4,
      i * 4
    );
  }
  let fontSets = 0;
  let drawCalls = 0;
  const mockCtx = {
    _font: "",
    set font(v) { this._font = v; fontSets++; },
    get font() { return this._font; },
    fillStyle: "",
    globalAlpha: 1,
    textBaseline: "",
    textAlign: "",
    fillText() { drawCalls++; },
  };
  const res = batch.flush(mockCtx);
  assert.equal(drawCalls, 200);
  assert.equal(res.opCount, 200);
  assert.ok(fontSets <= 3, `expected <= 3 font switches for 200 lines, got ${fontSets}`);
});

function createMockSurface(w, h) {
  const ops = { fillRect: 0, fillText: 0, drawImage: 0 };
  const ctx = {
    font: "",
    fillStyle: "",
    strokeStyle: "",
    lineWidth: 1,
    globalAlpha: 1,
    shadowColor: "",
    shadowBlur: 0,
    shadowOffsetY: 0,
    textAlign: "left",
    textBaseline: "top",
    save() {},
    restore() {},
    translate() {},
    setTransform() {},
    clearRect() {},
    beginPath() {},
    closePath() {},
    moveTo() {},
    lineTo() {},
    rect() {},
    arc() {},
    clip() {},
    fill() {},
    stroke() {},
    strokeRect() {},
    fillRect() { ops.fillRect++; },
    fillText() { ops.fillText++; },
    drawImage() { ops.drawImage++; },
  };
  return {
    width: w,
    height: h,
    style: {},
    _ops: ops,
    getContext() { return ctx; },
  };
}

test("CardAtlas packs slots, serves cache hits on repeated frames, and clears dangling refs on page eviction", () => {
  // 256x256 page = 262,144 bytes; cap at 524,288 bytes = max 2 pages
  const reg = VizDoc.createRegistry({
    budgetLimits: { atlasBytes: 524288, tileBytes: 1024 * 1024, fitBytes: 512 * 1024 },
    atlasOpts: { pageSize: 256, frameBudgetMs: 100, surfaceFactory: createMockSurface },
  });
  const atlas = reg.getAtlas();
  const dst = createMockSurface(400, 400);
  const dstCtx = dst.getContext("2d");

  let rasterCount = 0;
  const drawCardFn = (c) => {
    rasterCount++;
    c.fillRect(0, 0, 60, 80);
  };

  // Frame 1: cold miss -> rasterized once and blitted
  atlas.beginFrame();
  atlas.drawCard(dstCtx, 0, 0, 60, 80, "doc-a", 1.0, "doc-a|60x80|m1", 2, drawCardFn);
  assert.equal(rasterCount, 1);
  assert.equal(reg.telemetry.atlasMisses, 1);
  assert.equal(reg.telemetry.atlasHits, 0);

  // Frame 2: same key -> pure blit cache hit, zero re-raster
  atlas.beginFrame();
  atlas.drawCard(dstCtx, 10, 10, 60, 80, "doc-a", 1.0, "doc-a|60x80|m1", 2, drawCardFn);
  assert.equal(rasterCount, 1);
  assert.equal(reg.telemetry.atlasHits, 1);

  // Flood slots to force >2 pages and verify page eviction keeps VRAM bounded & cleans slots
  atlas.beginFrame();
  for (let i = 0; i < 18; i++) {
    atlas.drawCard(dstCtx, 0, 0, 80, 90, `flood-${i}`, 1.0, `flood-${i}|80x90|m1`, 2, drawCardFn);
  }
  const tel = reg.getTelemetry();
  assert.ok(tel.budget.atlasBytes <= 524288, `atlasBytes exceeded cap: ${tel.budget.atlasBytes}`);
  assert.ok(tel.atlas.pages <= 2, `expected <= 2 active pages, got ${tel.atlas.pages}`);
  assert.ok(tel.budget.evictions >= 1, "expected at least one LRU atlas page eviction");
});

test("renderFitStrip caches bitmaps in SurfaceBudget and returns exact monotonic geometry", () => {
  const reg = VizDoc.createRegistry({
    budgetLimits: { atlasBytes: 1024 * 1024, tileBytes: 1024 * 1024, fitBytes: 2 * 1024 * 1024 },
  });
  const md = [
    "---",
    "status: active",
    "---",
    "# Main Title",
    "",
    "Paragraph line one.",
    "## Table Section",
    "| A | B |",
    "| --- | --- |",
    "| 1 | 2 |",
    "",
    "```rust",
    "pub fn hello() {}",
    "```",
  ].join("\n");

  const dl = reg.getDisplayList({ id: "spec.md", name: "spec.md", kind: "doc", ft: "markdown" }, md);
  const lod = VizDoc.createLodPolicy("retina", 2);
  const target = createMockSurface(148, 260);

  const g1 = VizDoc.renderFitStrip(target, dl, { isDark: false }, lod, {
    width: 148,
    height: 260,
    dpr: 2,
    registry: reg,
    surfaceFactory: createMockSurface,
  });
  assert.equal(g1.cacheHit, false);
  assert.equal(g1.totalLines, md.split("\n").length);
  assert.ok(g1.contentBottom > g1.contentTop);
  assert.equal(reg.telemetry.fitMisses, 1);

  const g2 = VizDoc.renderFitStrip(target, dl, { isDark: false }, lod, {
    width: 148,
    height: 260,
    dpr: 2,
    registry: reg,
    surfaceFactory: createMockSurface,
  });
  assert.equal(g2.cacheHit, true);
  assert.equal(g2.contentTop, g1.contentTop);
  assert.equal(g2.contentBottom, g1.contentBottom);
  assert.equal(reg.telemetry.fitHits, 1);
  assert.ok(reg.getTelemetry().budget.fitBytes > 0);
});

test("L3 TileCache enforces fixed 512px tile height, <=16 tile ceiling, SurfaceBudget VRAM cap, and hit accounting", () => {
  const rsPath = path.join(repoRoot, "crates/fdu-core/src/index.rs");
  const rsText = fs.readFileSync(rsPath, "utf8");
  const reg = VizDoc.createRegistry({
    budgetLimits: { atlasBytes: 1024 * 1024, tileBytes: 8 * 1024 * 1024, fitBytes: 512 * 1024 },
  });
  const dl = reg.getDisplayList({ id: "index.rs", name: "index.rs", kind: "code", ft: "rust" }, rsText);
  const lod = VizDoc.createLodPolicy("retina", 2);
  const tileCache = VizDoc.createTileCache(reg, { maxTiles: 6, surfaceFactory: createMockSurface });
  const bucket = VizDoc.quantizeZoomBucket(0.35);

  // Render tile 0 cold, then hit it warm
  const t0a = tileCache.getTile(dl, 0, 260, bucket, { isDark: false }, lod, { dpr: 2 });
  assert.equal(t0a.cacheHit, false);
  assert.equal(t0a.surface.height, VizDoc.TILE_CSS_HEIGHT * 2);
  assert.ok(t0a.surface.height <= 512 * 3, "tile device height exceeded 512 * maxDpr");

  const t0b = tileCache.getTile(dl, 0, 260, bucket, { isDark: false }, lod, { dpr: 2 });
  assert.equal(t0b.cacheHit, true);
  assert.equal(reg.telemetry.tileHits, 1);
  assert.equal(reg.telemetry.tileMisses, 1);

  // Churn across 12 distinct tiles to verify <= maxTiles cap and SurfaceBudget VRAM cap
  for (let ti = 1; ti <= 12; ti++) {
    tileCache.getTile(dl, ti, 260, bucket, { isDark: false }, lod, { dpr: 2 });
    assert.ok(tileCache.activeCount() <= 6, `active tiles exceeded maxTiles: ${tileCache.activeCount()}`);
    assert.ok(reg.getTelemetry().budget.tileBytes <= 8 * 1024 * 1024, "tileBytes exceeded VRAM cap");
  }
  assert.ok(reg.getTelemetry().budget.evictions >= 6);
});

test("L3 renderRetinaTile renders Markdown frontmatter, tables, mermaid diagrams, and code fences losslessly", () => {
  const mdPath = path.join(repoRoot, "docs/project/specs/active/plan-2026-12-23-vizdoc-multiscale-document-rendering.md");
  const mdText = fs.readFileSync(mdPath, "utf8");
  const dl = VizDoc.buildDisplayList({ id: "vizdoc-spec.md", name: "vizdoc-spec.md", kind: "doc", ft: "markdown" }, mdText);
  const lod = VizDoc.createLodPolicy("retina", 2);

  const res = VizDoc.renderRetinaTile(dl, 0, 280, 0.45, { isDark: false }, lod, {
    dpr: 2,
    surfaceFactory: createMockSurface,
  });
  assert.ok(res.surface);
  assert.equal(res.surface.width, 280 * 2);
  assert.equal(res.surface.height, VizDoc.TILE_CSS_HEIGHT * 2);
  assert.ok(res.surface._ops.fillText > 20, `expected rich micro-text on tile 0, got ${res.surface._ops.fillText}`);
});

test("buildCoarseFallbackBlocks never emits blocks past totalLines on overlapping spans (A8)", () => {
  const dlCode = VizDoc.buildDisplayList({
    id: "overlap.rs",
    name: "overlap.rs",
    kind: "code",
    ft: "rust",
    loc: 10,
    syms: [
      [0, 1, 10, "WholeFile"],
      [2, 10, 10, "TailA"],
      [2, 10, 10, "TailB"],
    ],
  });
  for (const b of dlCode.blocks) {
    assert.ok(b.l0 >= 1 && b.l0 <= 10, `code l0 out of bounds: ${b.l0}`);
    assert.ok(b.l1 >= b.l0 && b.l1 <= 10, `code l1 out of bounds: ${b.l1}`);
  }

  const dlDoc = VizDoc.buildDisplayList({
    id: "overlap.md",
    name: "overlap.md",
    kind: "doc",
    ft: "markdown",
    loc: 8,
    doc: [
      [0, 1, 8, "Title"],
      [1, 8, 8, "SubA"],
      [2, 8, 8, "SubB"],
    ],
  });
  for (const b of dlDoc.blocks) {
    assert.ok(b.l0 >= 1 && b.l0 <= 8, `doc l0 out of bounds: ${b.l0}`);
    assert.ok(b.l1 >= b.l0 && b.l1 <= 8, `doc l1 out of bounds: ${b.l1}`);
  }
});

test("TileCache and renderFitStrip handle SurfaceBudget.put() rejection cleanly without phantom leaks (A5)", () => {
  const tinyReg = VizDoc.createRegistry({
    budgetLimits: { atlasBytes: 1024, tileBytes: 100, fitBytes: 100 },
  });
  const dl = tinyReg.getDisplayList(
    { id: "tiny.md", name: "tiny.md", kind: "doc", ft: "markdown" },
    "# Heading\n\nParagraph text.\n"
  );
  const lod = VizDoc.createLodPolicy("retina", 2);

  // TileCache rejects oversized tile -> returns null and leaves activeKeys empty
  const tc = VizDoc.createTileCache(tinyReg, { maxTiles: 4, surfaceFactory: createMockSurface });
  const tileRes = tc.getTile(dl, 0, 260, VizDoc.quantizeZoomBucket(0.4), { isDark: false }, lod, { dpr: 2 });
  assert.equal(tileRes, null);
  assert.equal(tc.activeCount(), 0);
  assert.equal(tinyReg.getTelemetry().budget.tileCount, 0);

  // renderFitStrip blits cleanly and leaves _fitGeoms empty when budget rejects caching
  const target = createMockSurface(148, 240);
  const createdSurfaces = [];
  const geom = VizDoc.renderFitStrip(target, dl, { isDark: false }, lod, {
    width: 148,
    height: 240,
    dpr: 2,
    registry: tinyReg,
    surfaceFactory: (w, h) => {
      const s = createMockSurface(w, h);
      createdSurfaces.push(s);
      return s;
    },
  });
  assert.equal(geom.cacheHit, false);
  assert.equal(tinyReg._fitGeoms.size, 0);
  assert.equal(tinyReg.getTelemetry().budget.fitCount, 0);
  assert.equal(createdSurfaces.length, 1);
  assert.equal(createdSurfaces[0].width, 0);
  assert.equal(createdSurfaces[0].height, 0);
});

test("CardAtlas isolates identical file indices across distinct ds.id datasets (A2) and prunes stale mips (A8)", () => {
  const savedGlobal = { VizDoc: globalThis.VizDoc, AtlasViews: globalThis.AtlasViews };
  try {
    globalThis.VizDoc = VizDoc;
    delete globalThis.AtlasViews;
    const viewsA = require(path.join(__dirname, "atlas_views_a.js"));
    const viewsC = require(path.join(__dirname, "atlas_views_c.js"));
    void viewsA;
    void viewsC;

    const A = globalThis.AtlasViews;
    // Patch a fresh mock-backed registry onto A._vizRegistry via _drawVizDocCard's shared registry
    const makeDs = (id, fname) => ({
      id,
      isDag: id === "lean_full",
      groups: { g0: { label: "G0", color: "#2563eb", tier: 0 } },
      zones: { z0: { label: "Z0", color: "#2563eb", rank: 0 } },
      ftPalette: { rust: { label: "Rust", light: "#c25d27", dark: "#f39d69" }, lean: { label: "Lean", light: "#467ced", dark: "#7da8ff" } },
      kindLabels: ["Type", "Fn"],
      kindColors: ["#2563eb", "#0d9488"],
      files: [{ i: 0, n: fname, p: `src/${fname}`, g: "g0", z: "z0", cat: "code", ft: id === "lean_full" ? "lean" : "rust", fam: id === "lean_full" ? "lean" : "rust", loc: 120, sc: 4, in: 1, out: 1, wsi: 0, wsl: 0, l: 0, sh: "leaf", kc: [2, 2], bar: [] }],
      edges: [],
    });

    const dsA = makeDs("fdu_full", "scan.rs");
    const dsB = makeDs("lean_full", "Prelude.lean");
    const dst = createMockSurface(400, 400);
    const dstCtx = dst.getContext("2d");

    // Verify drawLongThumbnail produces distinct DisplayLists for identical f.i across ds.id
    const reg = A._vizRegistry;
    reg.clear();
    const fitA = A.drawLongThumbnail(createMockSurface(148, 220), dsA.files[0], dsA, { isDark: false }, { width: 148, height: 220, surfaceFactory: createMockSurface });
    const fitB = A.drawLongThumbnail(createMockSurface(148, 220), dsB.files[0], dsB, { isDark: false }, { width: 148, height: 220, surfaceFactory: createMockSurface });
    assert.ok(fitA && fitB);
    assert.equal(reg.telemetry.displayListMisses, 2, "distinct ds.id with same f.i must compile distinct DisplayLists");
    assert.equal(reg.telemetry.displayListHits, 0);

    // Verify CardAtlas docKey isolation and stale mip pruning
    const regIso = VizDoc.createRegistry({
      atlasOpts: { pageSize: 256, frameBudgetMs: 100, surfaceFactory: createMockSurface },
    });
    const atlas = regIso.getAtlas();
    const keyA = `${dsA.id}:${dsA.files[0].i}:${dsA.files[0].p}`;
    const keyB = `${dsB.id}:${dsB.files[0].i}:${dsB.files[0].p}`;
    assert.notEqual(keyA, keyB);

    atlas.beginFrame(1.0);
    atlas.drawCard(dstCtx, 0, 0, 60, 80, keyA, 1.0, `${keyA}|60x80|m1`, 2, (c) => c.fillRect(0, 0, 60, 80));
    atlas.drawCard(dstCtx, 70, 0, 60, 80, keyB, 1.0, `${keyB}|60x80|m1`, 2, (c) => c.fillRect(0, 0, 60, 80));
    assert.equal(regIso.telemetry.atlasMisses, 2, "distinct datasets with same file index must not collide in CardAtlas");
    assert.equal(regIso.telemetry.atlasHits, 0);

    // Verify stale mip jobs are pruned per ownerId on beginFrame(nextMipStep, ownerId) (A8 + B1)
    const tightReg = VizDoc.createRegistry({
      atlasOpts: { pageSize: 256, frameBudgetMs: 0, surfaceFactory: createMockSurface },
    });
    const tightAtlas = tightReg.getAtlas();
    tightAtlas.beginFrame(1.0, "plateA");
    for (let i = 0; i < 8; i++) {
      tightAtlas.drawCard(dstCtx, 0, 0, 60, 80, `a:${i}`, 1.0, `a:${i}|m1`, 2, (c) => c.fillRect(0, 0, 60, 80));
    }
    const pendingAfterA = tightAtlas.stats().pending;
    assert.ok(pendingAfterA > 0);
    // Another plate zooming to 2.25 must not discard plateA's pending queue
    tightAtlas.beginFrame(2.25, "plateB");
    assert.equal(tightAtlas.stats().pending, pendingAfterA, "other plate beginFrame must preserve plateA pending jobs");
    for (let i = 0; i < 6; i++) {
      tightAtlas.drawCard(dstCtx, 0, 0, 60, 80, `b:${i}`, 2.25, `b:${i}|m2`, 2, (c) => c.fillRect(0, 0, 60, 80));
    }
    const pendingWithBoth = tightAtlas.stats().pending;
    assert.ok(pendingWithBoth > pendingAfterA, "plateB should enqueue its own pending jobs");
    const pendingBOnly = pendingWithBoth - pendingAfterA;
    // plateA zooming to 2.25 prunes only plateA's stale mip 1.0 jobs, keeping plateB's intact
    tightAtlas.beginFrame(2.25, "plateA");
    assert.equal(tightAtlas.stats().pending, pendingBOnly, "stale mipStep pending jobs for plateA should be pruned without touching plateB");
  } finally {
    globalThis.VizDoc = savedGlobal.VizDoc;
    if (savedGlobal.AtlasViews === undefined) delete globalThis.AtlasViews;
    else globalThis.AtlasViews = savedGlobal.AtlasViews;
  }
});

test("Tooltip builders escape HTML metacharacters in repository filenames and labels (A1)", () => {
  const savedGlobal = { VizDoc: globalThis.VizDoc, AtlasViews: globalThis.AtlasViews };
  try {
    globalThis.VizDoc = VizDoc;
    delete globalThis.AtlasViews;
    // Clear module cache so views bind fresh onto AtlasViews
    for (const fn of ["atlas_views_a.js", "atlas_views_c.js", "atlas_views_d.js"]) {
      delete require.cache[require.resolve(path.join(__dirname, fn))];
    }
    require(path.join(__dirname, "atlas_views_a.js"));
    require(path.join(__dirname, "atlas_views_c.js"));
    require(path.join(__dirname, "atlas_views_d.js"));

    const A = globalThis.AtlasViews;
    assert.equal(typeof A._util.escHtml, "function");
    const payload = '<img src=x onerror=alert(1)>.rs';
    const escaped = A._util.escHtml(payload);
    assert.ok(!escaped.includes("<img"), `expected escaped tag, got ${escaped}`);
    assert.ok(escaped.includes("&lt;img"));

    const ds = {
      id: "xss_test",
      isDag: false,
      groups: { g0: { label: '<b>Grp</b>', color: "#2563eb", tier: 0, desc: "<script>x</script>" } },
      zones: { z0: { label: '<i>Zone</i>', color: "#2563eb", rank: 0, desc: "<svg onload=1>" } },
      ftPalette: { rust: { label: '<img src=1>', light: "#c25d27", dark: "#f39d69" } },
      kindLabels: ['<b>Fn</b>'],
      kindColors: ["#2563eb"],
      files: [{ i: 0, n: payload, p: `src/${payload}`, g: "g0", z: "z0", cat: "code", ft: "rust", fam: "rust", loc: 50, sc: 2, in: 1, out: 0, wsi: 0, wsl: 0, l: 0, sh: "<bad>", kc: [2], bar: [] }],
      edges: [],
    };
    const tip = A._util.fileTip(ds.files[0], ds);
    assert.ok(!tip.html.includes("<img src=1>"), `unescaped famLabel in fileTip: ${tip.html}`);
    assert.ok(!tip.html.includes("<bad>"), `unescaped f.sh in fileTip: ${tip.html}`);
    assert.ok(!tip.html.includes("<b>Fn</b>"), `unescaped kindLabel in fileTip: ${tip.html}`);
  } finally {
    globalThis.VizDoc = savedGlobal.VizDoc;
    if (savedGlobal.AtlasViews === undefined) delete globalThis.AtlasViews;
    else globalThis.AtlasViews = savedGlobal.AtlasViews;
  }
});

test("Lean 4 DisplayList parses multi-line docstrings, inline comments, strings, primed sorry', attributes, and subtype // (A4)", () => {
  const leanSrc = [
    "module",
    "public meta import Mathlib.Algebra.Ring.Basic",
    "import all Mathlib.Init",
    "/-!",
    "  # Algebra Module Docstring",
    "  Do not use sorry or theorem fake inside docs",
    "-/",
    "namespace Mathlib.Demo",
    "@[simp]",
    "private noncomputable def evalNorm (x : Nat) : Nat := x",
    "@[simp] theorem inline_attr_thm : True := trivial",
    "@[ext] structure SubtypeBox where",
    "  val : { x : Nat // x > 0 }",
    "protected class HasTower (α : Type*) where",
    "  level : Nat",
    "scoped instance : HasTower Nat := ⟨0⟩",
    "def inlineBlockComment := /- sorry -/ 42",
    'def stringWithSorry := "do not use sorry"',
    "def sorry' := 1",
    "-- note: avoid sorry in finished proofs",
    "theorem primed_thm' (n : Nat) : n = n := by",
    "  sorry",
    "end Mathlib.Demo",
  ].join("\n");

  const dl = VizDoc.buildDisplayList(
    { id: "Mathlib/Demo.lean", name: "Demo.lean", path: "Mathlib/Demo.lean", kind: "code", ft: "lean4" },
    leanSrc
  );
  assert.equal(dl.schema, "vizdoc-ir/1");
  assert.equal(dl.totalLines, 23);
  const allLines = dl.blocks.flatMap((b) => b.lines || []);
  assert.equal(allLines.length, 23);

  assert.equal(allLines[0][1], VizDoc.TINT.KEYWORD); // module
  assert.equal(allLines[1][1], VizDoc.TINT.KEYWORD); // public meta import
  // Multi-line /-! ... -/ docstring lines 4..7 must ALL be COMMENT with zero false alerts/landmarks
  for (const li of [3, 4, 5, 6]) {
    assert.equal(allLines[li][1], VizDoc.TINT.COMMENT, `docstring line ${li + 1} must be COMMENT`);
    assert.equal(allLines[li][2], false, `docstring line ${li + 1} must not be landmark`);
  }
  assert.equal(allLines[8][1], VizDoc.TINT.KEYWORD);  // standalone @[simp]
  assert.equal(allLines[9][1], VizDoc.TINT.FN);       // private noncomputable def
  assert.equal(allLines[9][2], true);
  assert.equal(allLines[10][1], VizDoc.TINT.FN);      // @[simp] theorem inline_attr_thm
  assert.equal(allLines[10][2], true);
  assert.equal(allLines[11][1], VizDoc.TINT.TYPE);    // @[ext] structure SubtypeBox
  assert.equal(allLines[11][2], true);
  assert.equal(allLines[12][1], VizDoc.TINT.PLAIN);   // subtype // must NOT be COMMENT
  assert.equal(allLines[13][1], VizDoc.TINT.TYPE);    // protected class
  assert.equal(allLines[15][1], VizDoc.TINT.FN);      // scoped instance
  assert.equal(allLines[16][1], VizDoc.TINT.FN);      // /- sorry -/ must NOT be ALERT
  assert.equal(allLines[17][1], VizDoc.TINT.FN);      // "do not use sorry" must NOT be ALERT
  assert.equal(allLines[18][1], VizDoc.TINT.FN);      // primed sorry' must NOT be ALERT
  assert.equal(allLines[19][1], VizDoc.TINT.COMMENT); // -- sorry comment must NOT be ALERT
  assert.equal(allLines[21][1], VizDoc.TINT.ALERT);   // real sorry -> ALERT
  assert.equal(allLines[21][2], true);
  assert.equal(dl.meta.stats.alerts, 1, "exactly one real sorry alert expected");
});

test("splitTextChunks preserves ZWJ emoji, Regional Indicator flag parity, long combining runs, and surrogate safety (A5)", () => {
  const family = "👨‍👩‍👧‍👦";
  const accented = "e\u0301";
  const text1 = "a".repeat(1020) + family + "b".repeat(50);
  const chunks1 = VizDoc.splitTextChunks(text1, 1024);
  assert.equal(chunks1.join(""), text1);
  assert.equal(chunks1.length, 2);
  assert.ok(chunks1[1].startsWith(family));

  const text2 = "x".repeat(1023) + accented + "y".repeat(40);
  const chunks2 = VizDoc.splitTextChunks(text2, 1024);
  assert.equal(chunks2.join(""), text2);
  assert.ok(chunks2[1].startsWith(accented));

  // Regional Indicator parity ("🇺🇸".repeat(400) at maxLen = 1026 must never tear a flag pair)
  const flags = "🇺🇸".repeat(400);
  const flagChunks = VizDoc.splitTextChunks(flags, 1026);
  assert.equal(flagChunks.join(""), flags);
  for (const ch of flagChunks) {
    assert.equal(ch.length % 4, 0, `flag chunk length ${ch.length} tore a Regional Indicator pair`);
    assert.ok(ch.startsWith("🇺🇸") && ch.endsWith("🇺🇸"));
  }

  // Long combining-mark cluster (>64 code units) straddling boundary stays whole
  const longCluster = "a" + "\u0301".repeat(80);
  const text3 = "z".repeat(1000) + longCluster + "q".repeat(40);
  const chunks3 = VizDoc.splitTextChunks(text3, 1024);
  assert.equal(chunks3.join(""), text3);
  assert.ok(chunks3[1].startsWith(longCluster), "80-mark combining cluster must stay whole");

  // Single grapheme exceeding maxLen still avoids splitting a UTF-16 surrogate pair
  const hugeEmojiCluster = "👨" + "\u200d👩".repeat(400);
  const hugeChunks = VizDoc.splitTextChunks(hugeEmojiCluster, 1024);
  assert.equal(hugeChunks.join(""), hugeEmojiCluster);
  for (const ch of hugeChunks) {
    const last = ch.charCodeAt(ch.length - 1);
    assert.ok(!(last >= 0xd800 && last <= 0xdbff), "must not end chunk with lone high surrogate");
  }
});

test("Full-content stamp invalidates DisplayList, FitStrip, and TileCache on middle-offset same-length edits (A2)", () => {
  const reg = VizDoc.createRegistry();
  const baseA = "x".repeat(400) + "ALPHA" + "y".repeat(1595);
  const baseB = "x".repeat(400) + "OMEGA" + "y".repeat(1595);
  assert.equal(baseA.length, baseB.length);

  const dlA = reg.getDisplayList({ id: "big.rs", name: "big.rs", kind: "code", ft: "rust" }, baseA);
  const dlB = reg.getDisplayList({ id: "big.rs", name: "big.rs", kind: "code", ft: "rust" }, baseB);
  assert.notEqual(dlA, dlB, "middle-offset same-length mutation must compile fresh DisplayList");
  assert.notEqual(dlA.contentStamp, dlB.contentStamp);

  // Verify FitStrip & TileCache both treat mutated content as a cache miss (no stale bitmap)
  const lod = VizDoc.createLodPolicy("retina", 2);
  const dst = createMockSurface(148, 240);
  const f1 = VizDoc.renderFitStrip(dst, dlA, { isDark: false }, lod, { width: 148, height: 240, dpr: 2, registry: reg, surfaceFactory: createMockSurface });
  const f2 = VizDoc.renderFitStrip(dst, dlB, { isDark: false }, lod, { width: 148, height: 240, dpr: 2, registry: reg, surfaceFactory: createMockSurface });
  assert.equal(f1.cacheHit, false);
  assert.equal(f2.cacheHit, false, "FitStrip must not serve stale bitmap after content mutation");

  const tc = VizDoc.createTileCache(reg, { maxTiles: 8, surfaceFactory: createMockSurface });
  const zb = VizDoc.quantizeZoomBucket(0.4);
  const t1 = tc.getTile(dlA, 0, 260, zb, { isDark: false }, lod, { dpr: 2 });
  const t2 = tc.getTile(dlB, 0, 260, zb, { isDark: false }, lod, { dpr: 2 });
  assert.equal(t1.cacheHit, false);
  assert.equal(t2.cacheHit, false, "TileCache must not serve stale tile after content mutation");

  // Explicit contentStamp override
  const s1 = reg.getDisplayList({ id: "stamped.md", kind: "doc", ft: "markdown", contentStamp: "v1" }, "# Stamp One\n");
  const s1Hit = reg.getDisplayList({ id: "stamped.md", kind: "doc", ft: "markdown", contentStamp: "v1" }, "# Stamp One\n");
  const s2 = reg.getDisplayList({ id: "stamped.md", kind: "doc", ft: "markdown", contentStamp: "v2" }, "# Stamp Two\n");
  assert.equal(s1, s1Hit);
  assert.notEqual(s1, s2);
});

test("LodPolicy.toJSON() round-trips cleanly through createLodPolicy with identical hash", () => {
  const original = VizDoc.createLodPolicy("retina", 2.5);
  original.setRule("heading", { sketchPhysPx: 1.9, textPhysPx: 4.7 });
  original.setRule("table", { sketchPhysPx: 2.2, textPhysPx: 5.1 });
  const snap = original.toJSON();
  const restored = VizDoc.createLodPolicy(snap);
  assert.equal(restored.hash(), original.hash());
  assert.equal(restored.dpr, 2.5);
  assert.equal(restored.rules.heading.textPhysPx, 4.7);
  assert.equal(restored.rules.table.textPhysPx, 5.1);
});

test("CardAtlas cancelPending() cancels scheduled rAF and double dispose() is idempotent (A9)", () => {
  const savedRaf = globalThis.requestAnimationFrame;
  const savedCancel = globalThis.cancelAnimationFrame;
  const cancelledIds = [];
  let nextRafId = 100;
  try {
    globalThis.requestAnimationFrame = () => ++nextRafId;
    globalThis.cancelAnimationFrame = (id) => cancelledIds.push(id);

    const reg = VizDoc.createRegistry({
      atlasOpts: { pageSize: 256, frameBudgetMs: 0, surfaceFactory: createMockSurface },
    });
    const atlas = reg.getAtlas();
    const dst = createMockSurface(256, 256);
    const ctx = dst.getContext("2d");

    atlas.beginFrame(1.0, "plate02");
    for (let i = 0; i < 10; i++) {
      atlas.drawCard(ctx, 0, 0, 60, 80, `k:${i}`, 1.0, `k:${i}|m1`, 2, (c) => c.fillRect(0, 0, 60, 80));
    }
    assert.ok(atlas.stats().pending > 0);
    atlas.cancelPending();
    assert.equal(atlas.stats().pending, 0, "cancelPending clears pending queue");
    assert.equal(cancelledIds.length, 1, "cancelPending must invoke cancelAnimationFrame(pumpRafId)");
    assert.ok(atlas.stats().pages > 0, "cancelPending preserves already-rastered atlas pages");

    reg.dispose();
    reg.dispose();
    const tel = reg.getTelemetry();
    assert.equal(tel.displayListCount, 0);
    assert.equal(tel.atlas.pages, 0);
    assert.equal(tel.atlas.slots, 0);
    assert.equal(tel.budget.totalBytes, 0);
  } finally {
    if (savedRaf === undefined) delete globalThis.requestAnimationFrame;
    else globalThis.requestAnimationFrame = savedRaf;
    if (savedCancel === undefined) delete globalThis.cancelAnimationFrame;
    else globalThis.cancelAnimationFrame = savedCancel;
  }
});

test("ESM facade vizdoc.mjs exports every single standalone VizDoc symbol (A9)", async () => {
  const esm = await import(new URL("./vizdoc.mjs", import.meta.url).href);
  assert.equal(esm.SCHEMA_VERSION, "vizdoc-ir/1");
  assert.equal(esm.default, VizDoc);
  const expectedKeys = Object.keys(VizDoc).sort();
  const actualKeys = Object.keys(esm).filter((k) => k !== "default").sort();
  assert.deepEqual(actualKeys, expectedKeys, "vizdoc.mjs named exports must match vizdoc.js 1:1");
});

test("Staged handoff: disposing one TileCache preserves sibling TileCache tiles in shared Registry (A1)", () => {
  const reg = VizDoc.createRegistry();
  const lod = VizDoc.createLodPolicy("retina", 2);
  const dlA = reg.getDisplayList({ id: "viewA.md", kind: "doc", ft: "markdown" }, "# View A\n\nBody A.\n");
  const dlB = reg.getDisplayList({ id: "viewB.md", kind: "doc", ft: "markdown" }, "# View B\n\nBody B.\n");
  const cacheA = VizDoc.createTileCache(reg, { maxTiles: 8, surfaceFactory: createMockSurface });
  const cacheB = VizDoc.createTileCache(reg, { maxTiles: 8, surfaceFactory: createMockSurface });
  const zb = VizDoc.quantizeZoomBucket(0.4);

  cacheA.getTile(dlA, 0, 240, zb, { isDark: false }, lod, { dpr: 2 });
  cacheB.getTile(dlB, 0, 240, zb, { isDark: false }, lod, { dpr: 2 });
  assert.equal(reg.budget.stats().tileCount, 2);

  // Disposing view A must release ONLY view A's tiles and preserve view B's tile intact
  cacheA.clear();
  assert.equal(cacheA.activeCount(), 0);
  assert.equal(cacheB.activeCount(), 1);
  assert.equal(reg.budget.stats().tileCount, 1, "sibling TileCache entry must survive peer clear()");
  const hitB = cacheB.getTile(dlB, 0, 240, zb, { isDark: false }, lod, { dpr: 2 });
  assert.equal(hitB.cacheHit, true);

  cacheB.clear();
  assert.equal(reg.budget.stats().tileCount, 0);
});

test("mountTileRibbon & metabrowser plugin adapter handle null loadText, post-dispose guards, and sibling DOM isolation (A1, A6)", async () => {
  // Lightweight mock DOM covering mountTileRibbon + metabrowser-plugin-example/index.js
  function makeEl(tag) {
    const el = {
      tagName: String(tag).toUpperCase(),
      className: "",
      style: {},
      children: [],
      parentNode: null,
      scrollTop: 0,
      clientWidth: 260,
      clientHeight: 520,
      offsetHeight: 520,
      textContent: "",
      value: "38",
      attrs: {},
      listeners: new Map(),
      classList: {
        _set: new Set(),
        add(c) { this._set.add(c); },
        remove(c) { this._set.delete(c); },
        contains(c) { return this._set.has(c); },
      },
      setAttribute(k, v) { this.attrs[k] = v; },
      appendChild(child) {
        if (child.parentNode) child.parentNode.removeChild(child);
        child.parentNode = this;
        this.children.push(child);
        return child;
      },
      removeChild(child) {
        const idx = this.children.indexOf(child);
        if (idx >= 0) this.children.splice(idx, 1);
        child.parentNode = null;
        return child;
      },
      replaceChildren(...nodes) {
        for (const c of this.children.slice()) this.removeChild(c);
        for (const n of nodes) this.appendChild(n);
      },
      addEventListener(type, fn) {
        if (!this.listeners.has(type)) this.listeners.set(type, new Set());
        this.listeners.get(type).add(fn);
      },
      removeEventListener(type, fn) {
        const set = this.listeners.get(type);
        if (set) set.delete(fn);
      },
      getBoundingClientRect() { return { left: 0, top: 0, width: 260, height: 520 }; },
      getContext(kind) {
        if (tag === "canvas" && kind === "2d") return createMockSurface(260, 520).getContext("2d");
        return null;
      },
      set innerHTML(_v) {
        for (const c of this.children.slice()) this.removeChild(c);
      },
    };
    return el;
  }

  const saved = {
    document: globalThis.document,
    window: globalThis.window,
    getComputedStyle: globalThis.getComputedStyle,
    VizDoc: globalThis.VizDoc,
    requestAnimationFrame: globalThis.requestAnimationFrame,
    cancelAnimationFrame: globalThis.cancelAnimationFrame,
  };
  let rafCount = 0;
  let cancelCount = 0;
  try {
    globalThis.VizDoc = VizDoc;
    globalThis.requestAnimationFrame = () => ++rafCount;
    globalThis.cancelAnimationFrame = () => { cancelCount++; };
    globalThis.window = {
      addEventListener() {},
      removeEventListener() {},
    };
    globalThis.document = {
      documentElement: { dataset: { theme: "light" } },
      createElement: (tag) => makeEl(tag),
    };
    globalThis.getComputedStyle = () => ({ getPropertyValue: () => "" });

    // 1. mountTileRibbon post-dispose guard and sibling DOM preservation (A1)
    const reg = VizDoc.createRegistry();
    const host = makeEl("div");
    const ribbon = VizDoc.mountTileRibbon(host, { registry: reg });
    const dl = reg.getDisplayList({ id: "doc.md", kind: "doc", ft: "markdown" }, "# Hello\n\nWorld.\n");
    ribbon.setDoc(dl);
    assert.ok(reg.budget.stats().tileCount >= 1);

    // Simulate incoming staged view mounting a sibling node into host BEFORE old ribbon disposes
    const sibling = makeEl("div");
    host.appendChild(sibling);
    const rafBeforeDispose = rafCount;
    ribbon.dispose();
    assert.equal(sibling.parentNode, host, "dispose() must preserve sibling replacement nodes");
    assert.equal(reg.budget.stats().tileCount, 0);

    // Post-dispose method calls must be strict no-ops (zero tiles reallocated, zero new rAF)
    ribbon.setDoc(dl);
    ribbon.setZoom(0.6);
    ribbon.resize();
    assert.equal(reg.budget.stats().tileCount, 0, "post-dispose setDoc/setZoom must not reallocate tiles");
    assert.equal(rafCount, rafBeforeDispose, "post-dispose calls must not schedule new rAF");

    // 2. metabrowser-plugin-example/index.js handles null loadText & sibling isolation (A6)
    const pluginMod = await import(new URL("./metabrowser-plugin-example/index.js", import.meta.url).href);
    const views = new Map();
    const mb = { registerView(kind, id, def) { views.set(`${kind}:${id}`, def); } };
    const api = pluginMod.default(mb);
    assert.ok(api && views.has("source:vizdoc-ribbon"));

    const container = makeEl("div");
    const handle = views.get("source:vizdoc-ribbon").render(container, {
      path: "src/empty%25file.lean",
      loadText: async () => null,
    });
    await handle.ready; // Must NOT throw on null loadText
    const nextViewNode = makeEl("div");
    container.appendChild(nextViewNode);
    handle.cancelPending();
    handle.dispose();
    handle.dispose(); // Idempotent
    assert.equal(nextViewNode.parentNode, container, "plugin dispose() must not clear incoming replacement view");
    assert.ok(cancelCount >= 1);
  } finally {
    for (const [k, v] of Object.entries(saved)) {
      if (v === undefined) delete globalThis[k];
      else globalThis[k] = v;
    }
  }
});

test("100-cycle soak test across Registry, CardAtlas, FitStrip, and TileCache leaves zero leaked VRAM", () => {
  const reg = VizDoc.createRegistry({
    budgetLimits: { atlasBytes: 4 * 1024 * 1024, tileBytes: 4 * 1024 * 1024, fitBytes: 2 * 1024 * 1024 },
    atlasOpts: { pageSize: 256, frameBudgetMs: 100, surfaceFactory: createMockSurface },
  });
  const tileCache = VizDoc.createTileCache(reg, { maxTiles: 8, surfaceFactory: createMockSurface });
  const lod = VizDoc.createLodPolicy("retina", 2);
  const dst = createMockSurface(200, 300);
  const dstCtx = dst.getContext("2d");

  let peakTotalBytes = 0;
  for (let cycle = 0; cycle < 100; cycle++) {
    const md = `# Cycle ${cycle}\n\n## Section A\n\n` + "Body line of prose.\n".repeat(120);
    const dl = reg.getDisplayList({ id: `soak-${cycle}.md`, name: `soak-${cycle}.md`, kind: "doc", ft: "markdown" }, md);
    reg.getAtlas().beginFrame(1.0, "soak");
    reg.getAtlas().drawCard(dstCtx, 0, 0, 64, 96, `soak-${cycle}`, 1.0, `soak-${cycle}|m1`, 2, (c) => c.fillRect(0, 0, 64, 96));
    VizDoc.renderFitStrip(dst, dl, { isDark: cycle % 2 === 1 }, lod, {
      width: 148,
      height: 240,
      dpr: 2,
      registry: reg,
      surfaceFactory: createMockSurface,
    });
    const zb = VizDoc.quantizeZoomBucket(0.25 + (cycle % 5) * 0.1);
    tileCache.getTile(dl, 0, 260, zb, { isDark: false }, lod, { dpr: 2 });

    const st = reg.budget.stats();
    peakTotalBytes = Math.max(peakTotalBytes, st.totalBytes);
    assert.ok(st.atlasBytes <= st.caps.atlas, `atlas cap exceeded on cycle ${cycle}`);
    assert.ok(st.tileBytes <= st.caps.tile, `tile cap exceeded on cycle ${cycle}`);
    assert.ok(st.fitBytes <= st.caps.fit, `fit cap exceeded on cycle ${cycle}`);
    assert.ok(tileCache.activeCount() <= 8, `tile ceiling exceeded on cycle ${cycle}`);
  }

  assert.ok(peakTotalBytes > 0);
  tileCache.clear();
  reg.dispose();
  assert.equal(tileCache.activeCount(), 0);
  assert.equal(reg.budget.stats().totalBytes, 0, "all GPU VRAM bytes must be zero after dispose()");
  assert.equal(reg.getTelemetry().displayListCount, 0);
});

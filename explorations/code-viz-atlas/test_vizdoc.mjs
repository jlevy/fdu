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

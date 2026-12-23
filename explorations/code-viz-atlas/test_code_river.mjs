// Deterministic Node contract tests for standalone CodeRiver (code_river.js).
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import test from "node:test";

const require = createRequire(import.meta.url);
const CodeRiver = require("./code_river.js");

function createMockCtx() {
  const ops = [];
  const checkNum = (name, vals) => {
    for (const v of vals) {
      if (typeof v === "number" && !Number.isFinite(v)) {
        throw new Error(`Non-finite canvas coordinate in ${name}: ${v}`);
      }
    }
  };
  return {
    ops,
    font: "",
    fillStyle: "",
    strokeStyle: "",
    lineWidth: 1,
    globalAlpha: 1,
    textAlign: "left",
    textBaseline: "alphabetic",
    save() {},
    restore() {},
    beginPath() {},
    closePath() {},
    clip() {},
    setLineDash() {},
    rect(...a) { checkNum("rect", a); ops.push("rect"); },
    moveTo(...a) { checkNum("moveTo", a); ops.push("moveTo"); },
    lineTo(...a) { checkNum("lineTo", a); ops.push("lineTo"); },
    bezierCurveTo(...a) { checkNum("bezier", a); ops.push("bezier"); },
    quadraticCurveTo(...a) { checkNum("quad", a); ops.push("quad"); },
    arc(...a) { checkNum("arc", a); ops.push("arc"); },
    fillRect(...a) { checkNum("fillRect", a); ops.push("fillRect"); },
    strokeRect(...a) { checkNum("strokeRect", a); ops.push("strokeRect"); },
    fill() { ops.push("fill"); },
    stroke() { ops.push("stroke"); },
    fillText(txt, x, y) { checkNum("fillText", [x, y]); ops.push(`text:${txt}`); },
    strokeText(txt, x, y) { checkNum("strokeText", [x, y]); ops.push(`stext:${txt}`); },
    measureText(s) { return { width: String(s || "").length * 6.2 }; },
  };
}

const SAMPLE_SERIES = [
  { id: "thm", label: "Theorems", color: "#2563eb", dark: "#60a5fa", values: [10, 40, 120, 260, 410, 520] },
  { id: "lem", label: "Lemmas",   color: "#059669", dark: "#34d399", values: [5,  25, 80,  160, 240, 310] },
  { id: "def", label: "Defs",     color: "#7c3aed", dark: "#a78bfa", values: [8,  18, 45,  88,  130, 175] },
  { id: "doc", label: "Docs",     color: "#d97706", dark: "#fbbf24", values: [3,  12, 35,  90,  150, 210] },
];

const SAMPLE_LABELS = ["2021-06", "2022-06", "2023-06", "2024-06", "2025-06", "2026-06"];

test("CodeRiver exports clean standalone API without host globals", () => {
  assert.equal(typeof CodeRiver.computeRiverLayout, "function");
  assert.equal(typeof CodeRiver.renderRiver, "function");
  assert.equal(typeof CodeRiver.drawMiniRiver, "function");
});

test("computeRiverLayout handles all 4 modes with monotonic non-overlapping bands", () => {
  for (const mode of ["silhouette", "wiggle", "stacked", "normalized"]) {
    const lay = CodeRiver.computeRiverLayout(SAMPLE_SERIES, mode);
    assert.equal(lay.S, 4);
    assert.equal(lay.N, 6);
    for (let t = 0; t < lay.N; t++) {
      for (let s = 0; s < lay.S; s++) {
        assert.ok(Number.isFinite(lay.y0[s][t]) && Number.isFinite(lay.y1[s][t]));
        assert.ok(lay.y1[s][t] >= lay.y0[s][t], `${mode} band inverted at s=${s} t=${t}`);
        if (s > 0) {
          assert.ok(Math.abs(lay.y0[s][t] - lay.y1[s - 1][t]) < 1e-6, `${mode} bands not contiguous`);
        }
      }
      if (mode === "silhouette") {
        assert.ok(Math.abs(lay.y0[0][t] + lay.y1[lay.S - 1][t]) < 1e-6, "silhouette must be centered around 0");
      }
      if (mode === "stacked") {
        assert.equal(lay.y0[0][t], 0, "stacked mode must start at 0 baseline");
      }
      if (mode === "normalized") {
        assert.equal(lay.y0[0][t], 0);
        assert.ok(Math.abs(lay.y1[lay.S - 1][t] - 1) < 1e-6, "normalized mode must sum to 1.0");
      }
    }
  }
});

test("computeRiverLayout handles empty or all-zero series gracefully", () => {
  const empty = CodeRiver.computeRiverLayout([], "silhouette");
  assert.equal(empty.S, 0);
  assert.equal(empty.N, 0);
  const zeros = CodeRiver.computeRiverLayout([{ id: "z", label: "Zero", color: "#000", values: [0, 0, 0] }], "normalized");
  assert.equal(zeros.S, 1);
  assert.equal(zeros.N, 3);
  for (let t = 0; t < 3; t++) {
    assert.ok(Number.isFinite(zeros.y0[0][t]) && Number.isFinite(zeros.y1[0][t]));
  }
});

test("renderRiver renders all overlays with finite coordinates and returns pointer-exclusion-ready hitTest", () => {
  const ctx = createMockCtx();
  const pal = {
    isDark: false,
    surface: "#ffffff",
    bg: "#f8fafc",
    border: "#cbd5e1",
    borderSubtle: "#e2e8f0",
    text: "#16161a",
    textMeta: "#3b3b42",
    textMuted: "#64748b",
    accent: "#1474b8",
    fontSans: "sans-serif",
    fontSerif: "serif",
    fontMono: "monospace",
  };

  const api = CodeRiver.renderRiver(
    ctx,
    { x: 20, y: 20, w: 920, h: 360 },
    {
      series: SAMPLE_SERIES,
      labels: SAMPLE_LABELS,
      mode: "silhouette",
      pal,
      playheadFrac: 0.72,
      overlays: {
        prBars: { values: [50, 200, 696, 850, 1100, 1310], label: "PRs/mo" },
        milestones: [
          { idx: 2, label: "Lean 4 Port Peak", detail: "696 port PRs" },
          { idx: 4, label: "Module System", detail: "7,206 files" },
        ],
        shockwaves: [{ idx: 4, label: "#31786", mag: 7206, detail: "Move Mathlib to module system" }],
        currents: [{ fromIdx: 0, toIdx: 3, weight: 80 }],
      },
    }
  );

  assert.ok(ctx.ops.length > 40, "expected rich draw operations");
  assert.equal(typeof api.hitTest, "function");

  // Probe grid inside river plot to ensure valid hits with anchor & enclosing bounds
  let hits = 0;
  for (let gx = 80; gx <= 860; gx += 60) {
    for (let gy = 80; gy <= 320; gy += 30) {
      const h = api.hitTest(gx, gy);
      if (h) {
        hits++;
        assert.ok(h.anchor && Number.isFinite(h.anchor.x) && Number.isFinite(h.anchor.y));
        assert.ok(h.anchor.w > 0 && h.anchor.h > 0);
      }
    }
  }
  assert.ok(hits >= 10, `expected >= 10 river hits, got ${hits}`);
});

test("drawMiniRiver renders compact sparklines with zero non-finite geometry", () => {
  const ctx = createMockCtx();
  CodeRiver.drawMiniRiver(ctx, { x: 4, y: 4, w: 180, h: 52 }, [2, 10, 45, 90, 140], "#2563eb", false);
  assert.ok(ctx.ops.includes("fill"));
});

test("CodeRiver tooltip HTML escapes hostile series and milestone labels", () => {
  const ctx = createMockCtx();
  const pal = {
    isDark: false,
    surface: "#ffffff",
    bg: "#f8fafc",
    border: "#cbd5e1",
    borderSubtle: "#e2e8f0",
    text: "#16161a",
    textMeta: "#3b3b42",
    textMuted: "#64748b",
    accent: "#1474b8",
    fontSans: "sans-serif",
    fontSerif: "serif",
    fontMono: "monospace",
  };
  const api = CodeRiver.renderRiver(
    ctx,
    { x: 10, y: 10, w: 600, h: 280 },
    {
      series: [{ id: "s0", label: '<img src=x onerror=alert(1)>', color: "#2563eb", values: [100, 200, 300] }],
      labels: ['<b>2024</b>', '<i>2025</i>', '<script>x</script>'],
      mode: "stacked",
      pal,
    }
  );
  const h = api.hitTest(300, 150);
  assert.ok(h && h.tip, "expected hit with tip inside single stacked stream");
  assert.ok(!String(h.tip.html || "").includes("<img src=x"), `unescaped series label in html: ${h.tip.html}`);
  assert.ok(!String(h.tip.html || "").includes("<script>"), `unescaped bucket label in html: ${h.tip.html}`);
});

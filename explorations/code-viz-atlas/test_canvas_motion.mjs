import test from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const CM = require("./canvas_motion.js");

function createFakeCanvas(w = 400, h = 240) {
  const ops = [];
  const ctx = {
    globalAlpha: 1,
    setTransform() {},
    clearRect() {},
    drawImage(src) {
      ops.push({ op: "drawImage", alpha: ctx.globalAlpha, src });
    },
    fillRect() {
      ops.push({ op: "fillRect" });
    },
  };
  return {
    width: w,
    height: h,
    ops,
    getContext() {
      return ctx;
    },
  };
}

test("CanvasMotion parses CSS durations and evaluates monotonic CSS ease & reveal curves", () => {
  assert.equal(CM.parseCssMs("120ms", 99), 120);
  assert.equal(CM.parseCssMs("0.18s", 99), 180);
  assert.equal(CM.parseCssMs("", 120), 120);

  for (const curve of [CM.easeCss, CM.easeReveal]) {
    assert.equal(curve(0), 0);
    assert.equal(curve(1), 1);
    let prev = 0;
    for (let i = 1; i <= 20; i++) {
      const y = curve(i / 20);
      assert.ok(y >= prev && y <= 1, `curve must be monotonic: ${prev} -> ${y}`);
      prev = y;
    }
  }
});

test("createStageCompositor runs multi-frame hover & layout cross-dissolves and respects reduced motion", () => {
  const onscreen = createFakeCanvas(400, 240);
  const queue = [];
  let nextId = 1;
  let reduced = false;

  const comp = CM.createStageCompositor(onscreen, {
    createCanvas: () => createFakeCanvas(400, 240),
    raf: (cb) => {
      const id = nextId++;
      queue.push({ id, cb, active: true });
      return id;
    },
    cancelRaf: (id) => {
      for (const item of queue) if (item.id === id) item.active = false;
    },
    reducedMotionFn: () => reduced,
    tokensFn: () => ({ hoverMs: 120, layoutMs: 180 }),
  });

  // Initial paint draws directly without animation
  const api0 = comp.render({
    tw: 400,
    th: 240,
    transition: "hover",
    paint: (ctx) => {
      ctx.fillRect();
      return { tag: "init" };
    },
  });
  assert.deepEqual(api0, { tag: "init" });
  assert.equal(comp.isAnimating(), false);

  // Subsequent hover paints frame-1 pickup immediately (zero double-rAF lag) and schedules smooth multi-frame cross-dissolve
  onscreen.ops.length = 0;
  comp.render({
    tw: 400,
    th: 240,
    transition: "hover",
    paint: (ctx) => {
      ctx.fillRect();
      return { tag: "hov1" };
    },
  });
  assert.equal(comp.isAnimating(), true);
  const frame1Alphas = onscreen.ops.filter((o) => o.op === "drawImage" && o.alpha > 0 && o.alpha < 1).map((o) => o.alpha);
  assert.equal(frame1Alphas.length, 1, "must paint an immediate frame-1 blend with zero extra rAF dead-time");
  assert.ok(frame1Alphas[0] >= 0.25 && frame1Alphas[0] < 0.7, `expected crisp frame-1 pickup alpha, got ${frame1Alphas[0]}`);

  // Step through 3 frames at 0ms, 45ms, 130ms
  const runTick = (ts) => {
    const item = queue.shift();
    if (item && item.active) item.cb(ts);
  };
  runTick(1000);
  runTick(1045);
  assert.equal(comp.isAnimating(), true, "must still be cross-dissolving mid-way through 120ms");
  const blendAlphas = onscreen.ops.filter((o) => o.op === "drawImage" && o.alpha > 0 && o.alpha < 1).map((o) => o.alpha);
  assert.ok(blendAlphas.length >= 2, `expected intermediate blended frames, got ${JSON.stringify(blendAlphas)}`);
  assert.ok(blendAlphas[blendAlphas.length - 1] > blendAlphas[0], "blend alpha must increase across frames");

  runTick(1130);
  assert.equal(comp.isAnimating(), false, "must finish cleanly once duration elapses");

  // Reduced motion disables animation and paints directly in 1 frame
  reduced = true;
  comp.render({
    tw: 400,
    th: 240,
    transition: "layout",
    paint: (ctx) => {
      ctx.fillRect();
      return { tag: "reduced" };
    },
  });
  assert.equal(comp.isAnimating(), false);

  // Destroy zeroes internal offscreen backing stores cleanly
  comp.destroy();
  assert.equal(comp.isAnimating(), false);
});

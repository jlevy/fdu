// CodeRiver — Standalone Reusable ThemeRiver / Streamgraph Storyline Engine
//
// Zero-dependency Canvas2D library for rendering multi-series repository and
// mathematical-library storylines across time OR structural depth (L0 -> Lmax),
// with composable analytical overlay layers:
//   - Layout modes: "silhouette" (centered ThemeRiver), "wiggle" (Streamgraph),
//     "stacked" (cumulative zero-baseline), "normalized" (0-100% proportional share)
//   - Overlays: PR merge velocity histogram, deconflicted milestone pins,
//     refactoring shockwave beacons, cross-stream curved flow arcs, and interactive
//     click/drag playhead scrubbing
//   - Mini-River sparkline renderer for small-multiples domain cards
//   - Deterministic hitTest returning pointer-exclusion-ready anchor & enclosing rects
//
// Exports cleanly as window.CodeRiver in browsers and module.exports in Node.

((global) => {
  "use strict";

  function escHtml(s) {
    return String(s == null ? "" : s)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function hexA(hex, alpha) {
    const h = String(hex || "#64748b").replace("#", "");
    const full = h.length === 3 ? h[0] + h[0] + h[1] + h[1] + h[2] + h[2] : h;
    const n = parseInt(full, 16);
    if (Number.isNaN(n)) return `rgba(100,116,139,${alpha})`;
    return `rgba(${(n >> 16) & 255},${(n >> 8) & 255},${n & 255},${alpha})`;
  }

  function fmtK(n) {
    if (n >= 1e6) return (n / 1e6).toFixed(2) + "M";
    if (n >= 1e4) return (n / 1e3).toFixed(1) + "k";
    if (n >= 1e3) return (n / 1e3).toFixed(2) + "k";
    return String(Math.round(n));
  }

  function fitText(ctx, text, maxW) {
    if (!text || maxW <= 6) return "";
    if (ctx.measureText(text).width <= maxW) return text;
    const ell = "…";
    const ew = ctx.measureText(ell).width;
    let lo = 1;
    let hi = text.length;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (ctx.measureText(text.slice(0, mid)).width + ew <= maxW) lo = mid;
      else hi = mid - 1;
    }
    return text.slice(0, lo) + ell;
  }

  // Pure layout solver (unit-testable in Node with zero DOM!)
  // series: [{ id, label, color, dark?, values: number[] }]
  // mode: "silhouette" | "wiggle" | "stacked" | "normalized"
  function computeRiverLayout(series, mode) {
    const S = Array.isArray(series) ? series.length : 0;
    const N = S > 0 && Array.isArray(series[0].values) ? series[0].values.length : 0;
    if (S === 0 || N === 0) {
      return { S: 0, N: 0, y0: [], y1: [], totals: [], minY: 0, maxY: 1, mode: mode || "silhouette" };
    }

    const m = mode || "silhouette";
    const vals = series.map((sr) => {
      const out = new Float64Array(N);
      const src = sr.values || [];
      for (let t = 0; t < N; t++) out[t] = Math.max(0, Number(src[t]) || 0);
      return out;
    });

    const totals = new Float64Array(N);
    for (let t = 0; t < N; t++) {
      let sum = 0;
      for (let s = 0; s < S; s++) sum += vals[s][t];
      totals[t] = sum;
    }

    const y0 = Array.from({ length: S }, () => new Float64Array(N));
    const y1 = Array.from({ length: S }, () => new Float64Array(N));

    if (m === "normalized") {
      for (let t = 0; t < N; t++) {
        const tot = totals[t] || 1;
        let acc = 0;
        for (let s = 0; s < S; s++) {
          y0[s][t] = acc;
          acc += vals[s][t] / tot;
          y1[s][t] = acc;
        }
      }
      return { S, N, y0, y1, totals, minY: 0, maxY: 1, mode: m };
    }

    // Compute baseline g0[t]
    const g0 = new Float64Array(N);
    if (m === "stacked") {
      // Zero baseline
    } else if (m === "wiggle") {
      // Byron-Wattenberg minimum-wiggle streamgraph baseline
      for (let t = 0; t < N; t++) {
        let weighted = 0;
        for (let s = 0; s < S; s++) {
          weighted += (S - s) * vals[s][t];
        }
        g0[t] = -weighted / (S + 1);
      }
    } else {
      // Classic symmetric ThemeRiver silhouette baseline
      for (let t = 0; t < N; t++) {
        g0[t] = -totals[t] * 0.5;
      }
    }

    let minY = Infinity;
    let maxY = -Infinity;
    for (let t = 0; t < N; t++) {
      let acc = g0[t];
      if (acc < minY) minY = acc;
      for (let s = 0; s < S; s++) {
        y0[s][t] = acc;
        acc += vals[s][t];
        y1[s][t] = acc;
      }
      if (acc > maxY) maxY = acc;
    }

    if (!Number.isFinite(minY) || !Number.isFinite(maxY) || maxY <= minY) {
      minY = 0;
      maxY = 1;
    }
    return { S, N, y0, y1, totals, minY, maxY, mode: m };
  }

  // Smooth monotone cubic path helper between equally spaced X samples
  function traceSmoothCurve(ctx, xs, ys, reverse) {
    const n = xs.length;
    if (n === 0) return;
    if (n === 1) {
      ctx.lineTo(xs[0], ys[0]);
      return;
    }
    if (!reverse) {
      ctx.moveTo(xs[0], ys[0]);
      for (let i = 0; i < n - 1; i++) {
        const x0 = xs[i];
        const x1 = xs[i + 1];
        const xm = (x0 + x1) * 0.5;
        ctx.bezierCurveTo(xm, ys[i], xm, ys[i + 1], x1, ys[i + 1]);
      }
    } else {
      ctx.lineTo(xs[n - 1], ys[n - 1]);
      for (let i = n - 1; i > 0; i--) {
        const x1 = xs[i];
        const x0 = xs[i - 1];
        const xm = (x0 + x1) * 0.5;
        ctx.bezierCurveTo(xm, ys[i], xm, ys[i - 1], x0, ys[i - 1]);
      }
    }
  }

  // Render full interactive CodeRiver with composable analytical overlays!
  // rect: { x, y, w, h }
  // config: {
  //   labels: string[],             // X-axis tick labels (months or L0..Lmax)
  //   series: [{ id, label, short?, color, dark?, values: number[] }],
  //   mode: "silhouette" | "wiggle" | "stacked" | "normalized",
  //   unit: string,                 // e.g. "files", "decls", "LOC", "PRs"
  //   pal: ThemePalette,
  //   soloId?: string | null,       // focused/soloed stream id
  //   hoverBucket?: number | null,
  //   hoverSeries?: number | null,
  //   playheadT?: number | null,    // 0..1 interactive time playhead
  //   overlays?: {
  //     prBars?: { values: number[], label?: string, color?: string },
  //     milestones?: [{ idx, label, kind? }],
  //     shockwaves?: [{ idx, files, title, month? }],
  //     currents?: [{ fromIdx, toIdx, weight, label? }],
  //   },
  //   title?: string,
  //   subtitle?: string,
  //   enclosingId?: string,
  // }
  function renderRiver(ctx, rect, config) {
    const pal = config.pal || {};
    const isDark = !!pal.isDark;
    const fontSans = pal.fontSans || 'system-ui, -apple-system, sans-serif';
    const fontMono = pal.fontMono || 'ui-monospace, Menlo, monospace';
    const textCol = pal.text || (isDark ? "#e7ebef" : "#121212");
    const textMeta = pal.textMeta || (isDark ? "#aeb7c3" : "#4a535e");
    const textMuted = pal.textMuted || (isDark ? "#7c8591" : "#6d767e");
    const borderCol = pal.border || (isDark ? "#373d48" : "#d0d7de");
    const borderSub = pal.borderSubtle || (isDark ? "#282d38" : "#e5e9ef");
    const surfaceCol = pal.surface || (isDark ? "#1f232d" : "#ffffff");
    const accentCol = pal.accent || (isDark ? "#75b3ef" : "#0969da");

    const series = config.series || [];
    const labels = config.labels || [];
    const mode = config.mode || "silhouette";
    const unit = config.unit || "";
    const ov = config.overlays || {};

    const layout = computeRiverLayout(series, mode);
    const { S, N, y0, y1, totals, minY, maxY } = layout;

    const hasPrBars = !!(ov.prBars && Array.isArray(ov.prBars.values) && ov.prBars.values.length === N);
    const hasMilestones = !!(ov.milestones && ov.milestones.length > 0);
    const padL = config.padL != null ? config.padL : 14;
    const padR = config.padR != null ? config.padR : 14;
    const padT = config.padT != null ? config.padT : (hasMilestones ? 38 : 22);
    const prBandH = hasPrBars ? 46 : 0;
    const padB = (config.padB != null ? config.padB : 24) + prBandH;

    const rx = rect.x + padL;
    const ry = rect.y + padT;
    const rw = Math.max(40, rect.w - padL - padR);
    const rh = Math.max(40, rect.h - padT - padB);

    if (S === 0 || N === 0) {
      return {
        layout,
        plotRect: { x: rx, y: ry, w: rw, h: rh },
        hitTest: () => null,
      };
    }

    const xs = new Float64Array(N);
    for (let t = 0; t < N; t++) {
      xs[t] = N === 1 ? rx + rw * 0.5 : rx + (t / (N - 1)) * rw;
    }

    const yRange = Math.max(1e-9, maxY - minY);
    const mapY = (v) => ry + rh - ((v - minY) / yRange) * rh;

    // 1. Subtle architectural gridlines & X-axis year/depth ticks
    ctx.save();
    ctx.strokeStyle = borderSub;
    ctx.lineWidth = 0.7;
    const tickStride = Math.max(1, Math.ceil(N / Math.max(4, Math.floor(rw / 86))));
    ctx.font = `600 9.5px ${fontMono}`;
    ctx.fillStyle = textMuted;
    ctx.textAlign = "center";
    ctx.textBaseline = "top";
    for (let t = 0; t < N; t += tickStride) {
      const tx = xs[t];
      ctx.beginPath();
      ctx.moveTo(tx, ry);
      ctx.lineTo(tx, ry + rh + (hasPrBars ? prBandH : 0));
      ctx.stroke();
      if (labels[t]) {
        ctx.fillText(labels[t], tx, ry + rh + prBandH + 6);
      }
    }
    // Always label last point if well separated
    if ((N - 1) % tickStride >= Math.ceil(tickStride * 0.45) && labels[N - 1]) {
      ctx.textAlign = "right";
      ctx.fillText(labels[N - 1], xs[N - 1], ry + rh + prBandH + 6);
    }

    // 2. Smooth ThemeRiver Streams!
    const soloId = config.soloId || null;
    const hovS = config.hoverSeries != null ? config.hoverSeries : null;
    const screenY0 = [];
    const screenY1 = [];

    for (let s = 0; s < S; s++) {
      const sr = series[s];
      const topYs = new Float64Array(N);
      const botYs = new Float64Array(N);
      for (let t = 0; t < N; t++) {
        topYs[t] = mapY(y1[s][t]);
        botYs[t] = mapY(y0[s][t]);
      }
      screenY0.push(botYs);
      screenY1.push(topYs);

      const isSolo = soloId != null && sr.id === soloId;
      const isDim = (soloId != null && !isSolo) || (soloId == null && hovS != null && hovS !== s);
      const col = isDark && sr.dark ? sr.dark : sr.color;

      ctx.beginPath();
      traceSmoothCurve(ctx, xs, topYs, false);
      traceSmoothCurve(ctx, xs, botYs, true);
      ctx.closePath();

      ctx.fillStyle = hexA(col, isDim ? (isDark ? 0.16 : 0.15) : isSolo || hovS === s ? 0.94 : 0.80);
      ctx.fill();

      // Crisp architectural hairline separating streams
      ctx.strokeStyle = isDark ? "rgba(15,23,42,0.55)" : "rgba(255,255,255,0.68)";
      ctx.lineWidth = isSolo || hovS === s ? 1.4 : 0.7;
      ctx.stroke();
    }

    // 3. In-Stream Proportional Typography (label widest belly of each sufficiently tall ribbon!)
    for (let s = 0; s < S; s++) {
      const sr = series[s];
      const topYs = screenY1[s];
      const botYs = screenY0[s];
      let bestT = -1;
      let bestH = 0;
      const marginIdx = Math.max(1, Math.floor(N * 0.08));
      for (let t = marginIdx; t < N - marginIdx; t++) {
        const hAt = botYs[t] - topYs[t];
        if (hAt > bestH) {
          bestH = hAt;
          bestT = t;
        }
      }
      if (bestT < 0) {
        bestT = N - 1;
        bestH = botYs[bestT] - topYs[bestT];
      }
      if (bestH >= 14) {
        const isSolo = soloId != null && sr.id === soloId;
        const isDim = (soloId != null && !isSolo) || (soloId == null && hovS != null && hovS !== s);
        const fontPx = Math.min(12.5, Math.max(8.5, bestH * 0.38));
        ctx.font = `700 ${fontPx.toFixed(1)}px ${fontSans}`;
        const labelVal =
          config.labelValueMode === "sum"
            ? sr.values.reduce((acc, v) => acc + (Number(v) || 0), 0)
            : (sr.values[N - 1] || 0);
        const tag = bestH >= 24 ? `${sr.label} (${fmtK(labelVal)})` : (sr.short || sr.label);
        const lx = Math.max(rx + 42, Math.min(rx + rw - 64, xs[bestT]));
        const ly = (topYs[bestT] + botYs[bestT]) * 0.5;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.globalAlpha = isDim ? 0.3 : 0.96;
        // Subtle halo for high-contrast legibility over any OKLCH stream hue
        ctx.strokeStyle = isDark ? "rgba(15,23,42,0.75)" : "rgba(255,255,255,0.82)";
        ctx.lineWidth = 2.6;
        ctx.lineJoin = "round";
        ctx.strokeText(fitText(ctx, tag, rw * 0.32), lx, ly);
        ctx.fillStyle = isDark ? "#f8fafc" : "#0f172a";
        ctx.fillText(fitText(ctx, tag, rw * 0.32), lx, ly);
        ctx.globalAlpha = 1;
      }
    }

    // 4. Composable Overlay A: Cross-Stream Dependency Current Arcs (optional!)
    if (ov.currents && ov.currents.length > 0 && S >= 2) {
      const anchorT = Math.floor(N * 0.84);
      const maxW = Math.max(1, ...ov.currents.map((c) => c.weight || 1));
      for (const cur of ov.currents) {
        if (cur.fromIdx < 0 || cur.fromIdx >= S || cur.toIdx < 0 || cur.toIdx >= S) continue;
        const yA = (screenY0[cur.fromIdx][anchorT] + screenY1[cur.fromIdx][anchorT]) * 0.5;
        const yB = (screenY0[cur.toIdx][anchorT] + screenY1[cur.toIdx][anchorT]) * 0.5;
        const xA = xs[anchorT];
        const pull = Math.min(72, 18 + Math.abs(yB - yA) * 0.35);
        const col = isDark && series[cur.fromIdx].dark ? series[cur.fromIdx].dark : series[cur.fromIdx].color;
        ctx.beginPath();
        ctx.moveTo(xA, yA);
        ctx.quadraticCurveTo(xA + pull, (yA + yB) * 0.5, xA, yB);
        ctx.strokeStyle = hexA(col, 0.42);
        ctx.lineWidth = Math.max(1, (cur.weight / maxW) * 4.5);
        ctx.stroke();
      }
    }

    // 5. Composable Overlay B: PR Merge Velocity Histogram Band below the river!
    if (hasPrBars) {
      const prY0 = ry + rh + 6;
      const prH = prBandH - 10;
      const prVals = ov.prBars.values;
      const maxPr = Math.max(1, ...prVals);
      const barW = Math.max(2, (rw / Math.max(1, N)) * 0.72);
      const prCol = ov.prBars.color || accentCol;

      ctx.strokeStyle = borderSub;
      ctx.lineWidth = 0.8;
      ctx.beginPath();
      ctx.moveTo(rx, prY0 + prH);
      ctx.lineTo(rx + rw, prY0 + prH);
      ctx.stroke();

      for (let t = 0; t < N; t++) {
        const bh = Math.max(1, (prVals[t] / maxPr) * prH);
        const isHovT = config.hoverBucket === t;
        ctx.fillStyle = hexA(prCol, isHovT ? 0.95 : 0.42);
        ctx.fillRect(xs[t] - barW * 0.5, prY0 + prH - bh, barW, bh);
      }

      ctx.fillStyle = textMuted;
      ctx.font = `700 8.5px ${fontMono}`;
      ctx.textAlign = "left";
      ctx.textBaseline = "top";
      ctx.fillText(
        `${(ov.prBars.label || "MERGED PRS / MONTH").toUpperCase()} · PEAK ${maxPr.toLocaleString()}/MO`,
        rx + 2,
        prY0 + 1
      );
    }

    // 6. Composable Overlay C: Refactoring Shockwave Beacons!
    const shockHits = [];
    if (ov.shockwaves && ov.shockwaves.length > 0) {
      for (const sw of ov.shockwaves) {
        if (sw.idx == null || sw.idx < 0 || sw.idx >= N) continue;
        const sx = xs[sw.idx];
        const sy = ry + rh - 2;
        ctx.strokeStyle = hexA("#dc2626", isDark ? 0.5 : 0.38);
        ctx.lineWidth = 1;
        ctx.setLineDash([2, 2]);
        ctx.beginPath();
        ctx.moveTo(sx, ry + 2);
        ctx.lineTo(sx, sy);
        ctx.stroke();
        ctx.setLineDash([]);

        // Crimson diamond beacon at river floor
        ctx.fillStyle = "#dc2626";
        ctx.beginPath();
        ctx.moveTo(sx, sy - 5);
        ctx.lineTo(sx + 4.5, sy);
        ctx.lineTo(sx, sy + 5);
        ctx.lineTo(sx - 4.5, sy);
        ctx.closePath();
        ctx.fill();
        shockHits.push({ x: sx, y: sy, sw });
      }
    }

    // Precompute playhead pill reservation so top-rim milestone flags never collide with it
    let playheadBox = null;
    if (typeof config.playheadT === "number" && config.playheadT >= 0 && config.playheadT <= 1) {
      const px = rx + config.playheadT * rw;
      const pIdx = Math.min(N - 1, Math.max(0, Math.round(config.playheadT * (N - 1))));
      const pLbl = labels[pIdx] || `${Math.round(config.playheadT * 100)}%`;
      ctx.font = `700 9px ${fontMono}`;
      const pw = ctx.measureText(pLbl).width + 12;
      const pbx = Math.max(rx, Math.min(rx + rw - pw, px - pw * 0.5));
      playheadBox = { x: pbx, y: ry - 16, w: pw, h: 14, px, pLbl };
    }

    // 7. Composable Overlay D: Deconflicted Milestone Pins along top rim!
    if (hasMilestones) {
      const placedFlags = playheadBox ? [{ x: playheadBox.x, y: playheadBox.y, w: playheadBox.w }] : [];
      ctx.font = `700 8.5px ${fontMono}`;
      for (const ms of ov.milestones) {
        if (ms.idx == null || ms.idx < 0 || ms.idx >= N) continue;
        const mx = xs[ms.idx];
        const flagCol = ms.kind === "port" ? "#7c3aed" : ms.kind === "peak" ? "#dc2626" : accentCol;
        ctx.strokeStyle = hexA(flagCol, 0.55);
        ctx.lineWidth = 1;
        ctx.setLineDash([3, 3]);
        ctx.beginPath();
        ctx.moveTo(mx, ry - 4);
        ctx.lineTo(mx, ry + rh);
        ctx.stroke();
        ctx.setLineDash([]);

        const lbl = fitText(ctx, ms.label, 195);
        const fw = ctx.measureText(lbl).width + 10;
        let fx = Math.max(rx, Math.min(rx + rw - fw, mx - fw * 0.5));
        let fy = rect.y + 6;
        const collides = (cx, cy) =>
          placedFlags.some((p) => cx < p.x + p.w + 5 && cx + fw + 5 > p.x && Math.abs(cy - p.y) < 16);
        if (collides(fx, fy)) {
          fy = rect.y + 21;
        }
        if (collides(fx, fy) && playheadBox && fx + fw + 5 > playheadBox.x) {
          fx = Math.max(rx, playheadBox.x - fw - 6);
        }
        if (!collides(fx, fy)) {
          placedFlags.push({ x: fx, y: fy, w: fw });
          ctx.fillStyle = surfaceCol;
          ctx.fillRect(fx, fy, fw, 14);
          ctx.strokeStyle = flagCol;
          ctx.lineWidth = 1;
          ctx.strokeRect(fx, fy, fw, 14);
          ctx.fillStyle = textCol;
          ctx.textAlign = "left";
          ctx.textBaseline = "middle";
          ctx.fillText(lbl, fx + 5, fy + 7.2);
        }
      }
    }

    // 8. Active Hover Hairline & Interactive Time Playhead
    if (config.hoverBucket != null && config.hoverBucket >= 0 && config.hoverBucket < N) {
      const hx = xs[config.hoverBucket];
      ctx.strokeStyle = hexA(textCol, 0.45);
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      ctx.moveTo(hx, ry);
      ctx.lineTo(hx, ry + rh + prBandH);
      ctx.stroke();
    }

    if (playheadBox) {
      ctx.strokeStyle = accentCol;
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(playheadBox.px, ry - 4);
      ctx.lineTo(playheadBox.px, ry + rh + prBandH);
      ctx.stroke();

      ctx.font = `700 9px ${fontMono}`;
      ctx.fillStyle = accentCol;
      ctx.fillRect(playheadBox.x, playheadBox.y, playheadBox.w, playheadBox.h);
      ctx.fillStyle = "#ffffff";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(playheadBox.pLbl, playheadBox.x + playheadBox.w * 0.5, playheadBox.y + 7);
    }

    ctx.restore();

    const plotRect = { x: rx, y: ry, w: rw, h: rh + prBandH };
    const encId = config.enclosingId || "code-river";

    return {
      layout,
      plotRect,
      scrubRect: { x: rx, y: ry, w: rw, h: rh + prBandH },
      hitTest(mx, my) {
        if (mx < rx - 6 || mx > rx + rw + 6 || my < ry - 6 || my > ry + rh + prBandH + 6) return null;

        // Check shockwave diamond beacons first!
        for (const sh of shockHits) {
          if (Math.hypot(mx - sh.x, my - sh.y) <= 8) {
            const filesCnt = Number(sh.sw.files != null ? sh.sw.files : sh.sw.mag || 0);
            const swTitle = sh.sw.title || sh.sw.detail || sh.sw.label || "Major refactoring PR";
            return {
              id: `${encId}:sw:${sh.sw.idx}`,
              bucketIdx: sh.sw.idx,
              seriesIdx: null,
              scrubT: N > 1 ? sh.sw.idx / (N - 1) : 1,
              anchor: { x: sh.x - 8, y: sh.y - 8, w: 16, h: 16 },
              tip: {
                title: `Refactoring Shockwave · ${sh.sw.month || labels[sh.sw.idx] || ""}`,
                path: `${filesCnt.toLocaleString()} .lean files touched in a single PR`,
                html: `<span style="color:#dc2626;font-weight:700">◆</span> ${escHtml(swTitle)}`,
              },
            };
          }
        }

        const frac = Math.max(0, Math.min(1, (mx - rx) / Math.max(1, rw)));
        const t = Math.min(N - 1, Math.max(0, Math.round(frac * (N - 1))));

        // Identify exact stream ribbon under (mx, my)
        let hitS = null;
        for (let s = 0; s < S; s++) {
          const topY = screenY1[s][t];
          const botY = screenY0[s][t];
          if (my >= topY - 1 && my <= botY + 1) {
            hitS = s;
            break;
          }
        }

        const tot = totals[t] || 0;
        const rows = series
          .map((sr, si) => ({ sr, si, v: sr.values[t] || 0 }))
          .filter((r) => r.v > 0)
          .sort((a, b) => b.v - a.v)
          .slice(0, 8)
          .map((r) => {
            const pct = tot > 0 ? ((r.v / tot) * 100).toFixed(1) : "0.0";
            const col = isDark && r.sr.dark ? r.sr.dark : r.sr.color;
            const bold = r.si === hitS ? "font-weight:800;text-decoration:underline" : "";
            return `<div style="display:flex;justify-content:space-between;gap:10px;${bold}"><span><span style="color:${escHtml(col)}">■</span> ${escHtml(r.sr.label)}</span><span style="font-variant-numeric:tabular-nums"><b>${r.v.toLocaleString()}</b> (${pct}%)</span></div>`;
          })
          .join("");

        const prNote =
          hasPrBars && ov.prBars.values[t] != null
            ? `<div style="margin-top:5px;padding-top:4px;border-top:1px solid var(--border-subtle)">${escHtml(ov.prBars.label || "Merged PRs")} in ${escHtml(labels[t] || "")}: <b>${Number(ov.prBars.values[t]).toLocaleString()}</b></div>`
            : "";

        return {
          id: `${encId}:t:${t}:s:${hitS != null ? hitS : -1}`,
          bucketIdx: t,
          seriesIdx: hitS,
          seriesId: hitS != null ? series[hitS].id : null,
          scrubT: N > 1 ? t / (N - 1) : 1,
          anchor: { x: xs[t] - 6, y: ry, w: 12, h: rh + prBandH },
          tip: {
            title: `${labels[t] || `Slice #${t + 1}`}${hitS != null ? ` · ${series[hitS].label}` : ""}`,
            path: `Total: ${tot.toLocaleString()}${unit ? " " + unit : ""} · Click a stream to solo, drag to scrub`,
            html: `${rows}${prNote}`,
          },
        };
      },
    };
  }

  // Compact Mini Code River sparkline (used inside Plate M4 Small Multiples cards!)
  function drawMiniRiver(ctx, rect, values, color, isDark) {
    if (!values || values.length < 2) return;
    const N = values.length;
    let maxV = 1;
    for (let i = 0; i < N; i++) {
      if (values[i] > maxV) maxV = values[i];
    }
    const { x, y, w, h } = rect;
    const xs = new Float64Array(N);
    const topYs = new Float64Array(N);
    const botYs = new Float64Array(N);
    const midY = y + h * 0.5;
    for (let i = 0; i < N; i++) {
      xs[i] = x + (i / (N - 1)) * w;
      const half = Math.max(0.6, (values[i] / maxV) * (h * 0.46));
      topYs[i] = midY - half;
      botYs[i] = midY + half;
    }
    ctx.save();
    ctx.beginPath();
    traceSmoothCurve(ctx, xs, topYs, false);
    traceSmoothCurve(ctx, xs, botYs, true);
    ctx.closePath();
    ctx.fillStyle = hexA(color, isDark ? 0.72 : 0.68);
    ctx.fill();
    // Crisp central spine
    ctx.strokeStyle = hexA(color, 0.95);
    ctx.lineWidth = 0.7;
    ctx.beginPath();
    ctx.moveTo(x, midY);
    ctx.lineTo(x + w, midY);
    ctx.stroke();
    ctx.restore();
  }

  const CodeRiver = {
    computeRiverLayout,
    renderRiver,
    drawMiniRiver,
  };

  if (typeof module !== "undefined" && module.exports) {
    module.exports = CodeRiver;
  }
  if (global && typeof global === "object") {
    global.CodeRiver = CodeRiver;
  }
})(typeof globalThis !== "undefined" ? globalThis : typeof window !== "undefined" ? window : this);

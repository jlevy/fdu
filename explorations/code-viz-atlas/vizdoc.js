// VizDoc — Standalone Multi-Scale Retina Document Rendering Engine
//
// Zero-dependency, host-agnostic module implementing the VizDoc object graph:
//   VizDocRegistry -> SurfaceBudget, CardAtlas (L1), VizDoc (per document)
//   VizDoc         -> DisplayList (vizdoc-ir/1), LodPolicy (physPx ElementRules),
//                     LineWindow sync, and L0..L4 scale renderers:
//                     Mark -> Card -> FitStrip -> TileRibbon -> DomReader
//
// Decoupled from fdu internals and visualization plate code so it can stay
// contained here, extract into a standalone package, or serve as a metabrowser
// plugin. Exports cleanly as window.VizDoc in browsers and module.exports in Node.

((global) => {
  "use strict";

  // ---------------------------------------------------------------------------
  // 1. MEASURED LIMITS & CONSTANTS
  // Bounds follow metabrowser's empirical Chromium + macOS WebKit cost model
  // (docs/arch-large-content-rendering.md) and Canvas2D GPU backing-store limits.
  // ---------------------------------------------------------------------------
  const SCHEMA_VERSION = "vizdoc-ir/1";

  // WebKit lays out a single multi-megabyte text node 2.5-4.5x slower than nodes
  // split at its HTML parser's 65,536 UTF-16 code-unit chunk boundary.
  const TEXT_NODE_MAX_LENGTH = 65536;

  // Uniform syntax-highlight ceiling to bound DOM span count and main-thread lexing.
  const SYNTAX_HIGHLIGHT_MAX_BYTES = 256 * 1024;

  // Deferred-layout chunk size for content-visibility: auto Markdown sections
  // (128 lines measured as the scroll-to-middle sweet spot on 8 MiB payloads).
  const MARKDOWN_SECTION_LINES = 128;

  // Fixed Tier/L3 tile height: 512 CSS px = 1,024 device px at 2x, 1,536 at 3x
  // (an order of magnitude below Chrome/WebKit's ~16,384 device px Canvas2D cap).
  const TILE_CSS_HEIGHT = 512;
  const MAX_CACHED_TILES = 16;
  const MAX_DISPLAY_LISTS = 64;
  const CODE_RUN_BLOCK_LINES = 32;

  const DEFAULT_BUDGET_LIMITS = Object.freeze({
    atlasBytes: 64 * 1024 * 1024, // L1 CardAtlas shared GPU texture pages
    tileBytes: 24 * 1024 * 1024,  // L3 TileRibbon active RetinaTile LRU
    fitBytes: 8 * 1024 * 1024,    // L2 FitStrip cached overview bitmaps
  });

  const MIP_STEPS = Object.freeze([1.0, 1.5, 2.25, 3.5]);
  const ZOOM_BUCKET_RATIO = 1.2;

  // Priority metadata keys elevated into MetaField[] strips
  const IMPORTANT_FM_KEYS = Object.freeze([
    "status", "verdict", "outcome", "date", "type", "bead",
    "issue", "regime", "target", "delta", "effect", "author",
  ]);

  // Compact semantic tint codes for pre-classified code lines (zero regexes at paint time)
  const TINT = Object.freeze({
    PLAIN: 0,
    COMMENT: 1,
    TYPE: 2,
    FN: 3,
    KEYWORD: 4,
    KEY: 5,
    ALERT: 6,
  });

  // ---------------------------------------------------------------------------
  // 2. PHYSICAL-PIXEL LOD POLICY & ELEMENT RULES
  // physPx = cssFontPx * zoom * dpr
  // Smooth four-state progression: omit -> sketch -> blend -> text
  // ---------------------------------------------------------------------------
  const ELEMENT_CLASSES = Object.freeze([
    "title",
    "frontmatter",
    "heading",
    "codeLandmark",
    "table",
    "diagram",
    "prose",
    "code",
  ]);

  const LOD_PRESETS = Object.freeze({
    retina: Object.freeze({
      label: "Retina Text",
      rampPhysPx: 1.5,
      minLinePitchPx: 2.8,
      rules: Object.freeze({
        title:        Object.freeze({ sketchPhysPx: 1.5, textPhysPx: 3.6 }),
        frontmatter:  Object.freeze({ sketchPhysPx: 1.8, textPhysPx: 4.0 }),
        heading:      Object.freeze({ sketchPhysPx: 1.6, textPhysPx: 4.0 }),
        codeLandmark: Object.freeze({ sketchPhysPx: 1.6, textPhysPx: 3.8 }),
        table:        Object.freeze({ sketchPhysPx: 2.0, textPhysPx: 4.2 }),
        diagram:      Object.freeze({ sketchPhysPx: 4.0, textPhysPx: 4.6 }),
        prose:        Object.freeze({ sketchPhysPx: 1.6, textPhysPx: 4.4 }),
        code:         Object.freeze({ sketchPhysPx: 1.6, textPhysPx: 4.4 }),
      }),
    }),
    ultra: Object.freeze({
      label: "Ultra Micro",
      rampPhysPx: 1.2,
      minLinePitchPx: 2.2,
      rules: Object.freeze({
        title:        Object.freeze({ sketchPhysPx: 1.2, textPhysPx: 2.8 }),
        frontmatter:  Object.freeze({ sketchPhysPx: 1.5, textPhysPx: 3.2 }),
        heading:      Object.freeze({ sketchPhysPx: 1.4, textPhysPx: 3.2 }),
        codeLandmark: Object.freeze({ sketchPhysPx: 1.4, textPhysPx: 3.0 }),
        table:        Object.freeze({ sketchPhysPx: 1.8, textPhysPx: 3.4 }),
        diagram:      Object.freeze({ sketchPhysPx: 3.2, textPhysPx: 3.8 }),
        prose:        Object.freeze({ sketchPhysPx: 1.4, textPhysPx: 3.4 }),
        code:         Object.freeze({ sketchPhysPx: 1.4, textPhysPx: 3.4 }),
      }),
    }),
    sketch: Object.freeze({
      label: "Editorial Sketch",
      rampPhysPx: 1.8,
      minLinePitchPx: 3.0,
      rules: Object.freeze({
        title:        Object.freeze({ sketchPhysPx: 1.5, textPhysPx: 6.8 }),
        frontmatter:  Object.freeze({ sketchPhysPx: 1.8, textPhysPx: 9.0 }),
        heading:      Object.freeze({ sketchPhysPx: 1.6, textPhysPx: 6.4 }),
        codeLandmark: Object.freeze({ sketchPhysPx: 1.6, textPhysPx: 7.2 }),
        table:        Object.freeze({ sketchPhysPx: 2.0, textPhysPx: 9.6 }),
        diagram:      Object.freeze({ sketchPhysPx: 4.0, textPhysPx: 10.0 }),
        prose:        Object.freeze({ sketchPhysPx: 1.6, textPhysPx: 11.6 }),
        code:         Object.freeze({ sketchPhysPx: 1.6, textPhysPx: 9.6 }),
      }),
    }),
  });

  function resolveDevicePixelRatio(explicitDpr) {
    if (typeof explicitDpr === "number" && explicitDpr > 0) {
      return Math.min(3, Math.max(1, explicitDpr));
    }
    const raw = typeof global.devicePixelRatio === "number" ? global.devicePixelRatio : 1;
    return Math.min(3, Math.max(1, raw || 1));
  }

  function createLodPolicy(presetOrOpt, explicitDpr) {
    let presetKey = "retina";
    let customOverrides = null;
    let rampOverride = null;
    let pitchOverride = null;

    if (typeof presetOrOpt === "string") {
      if (LOD_PRESETS[presetOrOpt]) presetKey = presetOrOpt;
    } else if (presetOrOpt && typeof presetOrOpt === "object") {
      if (typeof presetOrOpt.preset === "string" && LOD_PRESETS[presetOrOpt.preset]) {
        presetKey = presetOrOpt.preset;
      }
      if (presetOrOpt.rules && typeof presetOrOpt.rules === "object") {
        customOverrides = presetOrOpt.rules;
      }
      if (typeof presetOrOpt.rampPhysPx === "number" && presetOrOpt.rampPhysPx > 0) {
        rampOverride = presetOrOpt.rampPhysPx;
      }
      if (typeof presetOrOpt.minLinePitchPx === "number" && presetOrOpt.minLinePitchPx > 0) {
        pitchOverride = presetOrOpt.minLinePitchPx;
      }
    }

    const base = LOD_PRESETS[presetKey];
    const dpr = resolveDevicePixelRatio(explicitDpr);
    const rampPhysPx = rampOverride != null ? rampOverride : base.rampPhysPx;
    const minLinePitchPx = pitchOverride != null ? pitchOverride : base.minLinePitchPx;

    const rules = {};
    for (let i = 0; i < ELEMENT_CLASSES.length; i++) {
      const k = ELEMENT_CLASSES[i];
      const br = base.rules[k];
      const ov = customOverrides && customOverrides[k];
      const sketchPhysPx = ov && typeof ov.sketchPhysPx === "number" ? Math.max(0.5, ov.sketchPhysPx) : br.sketchPhysPx;
      const textPhysPx = ov && typeof ov.textPhysPx === "number" ? Math.max(sketchPhysPx, ov.textPhysPx) : br.textPhysPx;
      rules[k] = { sketchPhysPx, textPhysPx };
    }

    let cachedHash = null;
    function computeHash() {
      const parts = [presetKey, dpr.toFixed(2), rampPhysPx.toFixed(2), minLinePitchPx.toFixed(2)];
      for (let i = 0; i < ELEMENT_CLASSES.length; i++) {
        const k = ELEMENT_CLASSES[i];
        const r = rules[k];
        parts.push(`${r.sketchPhysPx.toFixed(2)}:${r.textPhysPx.toFixed(2)}`);
      }
      return parts.join("|");
    }

    const policy = {
      preset: presetKey,
      label: customOverrides ? `${base.label} (Custom)` : base.label,
      dpr,
      rampPhysPx,
      minLinePitchPx,
      rules,

      resolve(elementClass, cssFontPx, zoom) {
        const z = typeof zoom === "number" && zoom > 0 ? zoom : 1;
        const rule = rules[elementClass] || rules.prose;
        const physPx = Math.max(0, (cssFontPx || 0) * z * policy.dpr);
        if (physPx < rule.sketchPhysPx) {
          return { mode: "omit", textAlpha: 0, sketchAlpha: 0, physPx };
        }
        if (physPx < rule.textPhysPx) {
          return { mode: "sketch", textAlpha: 0, sketchAlpha: 1, physPx };
        }
        const ramp = Math.max(0.01, policy.rampPhysPx);
        if (physPx < rule.textPhysPx + ramp) {
          const t = (physPx - rule.textPhysPx) / ramp;
          return { mode: "blend", textAlpha: t, sketchAlpha: 1 - t, physPx };
        }
        return { mode: "text", textAlpha: 1, sketchAlpha: 0, physPx };
      },

      setRule(elementClass, patch) {
        if (!rules[elementClass] || !patch) return policy;
        const cur = rules[elementClass];
        const nextSketch = typeof patch.sketchPhysPx === "number" ? Math.max(0.5, patch.sketchPhysPx) : cur.sketchPhysPx;
        const nextText = typeof patch.textPhysPx === "number" ? Math.max(nextSketch, patch.textPhysPx) : cur.textPhysPx;
        rules[elementClass] = { sketchPhysPx: nextSketch, textPhysPx: nextText };
        cachedHash = null;
        return policy;
      },

      cloneWith(patch) {
        const merged = {};
        for (let i = 0; i < ELEMENT_CLASSES.length; i++) {
          const k = ELEMENT_CLASSES[i];
          merged[k] = { ...rules[k], ...(patch && patch.rules && patch.rules[k]) };
        }
        return createLodPolicy(
          {
            preset: (patch && patch.preset) || presetKey,
            rules: merged,
            rampPhysPx: patch && patch.rampPhysPx != null ? patch.rampPhysPx : policy.rampPhysPx,
            minLinePitchPx: patch && patch.minLinePitchPx != null ? patch.minLinePitchPx : policy.minLinePitchPx,
          },
          patch && patch.dpr != null ? patch.dpr : policy.dpr
        );
      },

      hash() {
        if (!cachedHash) cachedHash = computeHash();
        return cachedHash;
      },
    };

    return policy;
  }

  // ---------------------------------------------------------------------------
  // 3. CALIBRATED O(1) MICRO-TEXT CLIPPER & FONT-BATCHED CANVAS2D DRAW HELPER
  // Measures average glyph advance once per font family; zero measureText() in
  // inner raster loops.
  // ---------------------------------------------------------------------------
  const DEFAULT_CHAR_RATIO = Object.freeze({
    mono: 0.60,
    sans: 0.49,
    serif: 0.48,
  });

  function createTextMetricsCache() {
    const ratios = { ...DEFAULT_CHAR_RATIO };
    const sample = "etaoin shrdlu 0123456789 ABCDEFGHIJKLMNOPQRSTUVWXYZ";

    function calibrate(fontMap) {
      if (!fontMap || typeof document === "undefined") return;
      try {
        const c = document.createElement("canvas");
        const ctx = c.getContext("2d");
        if (!ctx) return;
        const probePx = 20;
        for (const key of ["mono", "sans", "serif"]) {
          const fam = fontMap[key];
          if (!fam) continue;
          ctx.font = `400 ${probePx}px ${fam}`;
          const m = ctx.measureText(sample);
          if (m && m.width > 0) {
            const r = m.width / (sample.length * probePx);
            if (r >= 0.32 && r <= 0.85) ratios[key] = r;
          }
        }
      } catch (_err) {
        // Keep deterministic defaults when running headless/non-DOM
      }
    }

    function clipMicro(str, maxW, pxSize, familyKind) {
      if (!str || maxW <= 3 || pxSize <= 0) return "";
      const k = familyKind === true ? "mono" : familyKind === false || !familyKind ? "serif" : familyKind;
      const r = ratios[k] || DEFAULT_CHAR_RATIO.sans;
      const chW = Math.max(0.65, pxSize * r);
      const maxCh = Math.max(2, Math.floor(maxW / chW));
      return str.length > maxCh ? str.slice(0, maxCh) : str;
    }

    return { ratios, calibrate, clipMicro };
  }

  const sharedMetrics = createTextMetricsCache();

  // Font-batched Canvas2D text queue: reduces ctx.font assignments from O(lines)
  // to O(unique style groups) within each tile or thumbnail raster pass.
  function createDrawBatch() {
    const buckets = new Map();
    let opCount = 0;

    return {
      push(font, fillStyle, alpha, baseline, align, text, x, y) {
        if (!text || alpha <= 0.01) return;
        const aQuant = Math.round(Math.min(1, Math.max(0, alpha)) * 20) / 20;
        const key = `${font}\0${fillStyle}\0${aQuant}\0${baseline || "middle"}\0${align || "left"}`;
        let list = buckets.get(key);
        if (!list) {
          list = { font, fillStyle, alpha: aQuant, baseline: baseline || "middle", align: align || "left", items: [] };
          buckets.set(key, list);
        }
        list.items.push(text, x, y);
        opCount++;
      },

      flush(ctx) {
        let stateSwitches = 0;
        let lastFont = "";
        let lastFill = "";
        let lastAlpha = -1;
        let lastBase = "";
        let lastAlign = "";

        for (const group of buckets.values()) {
          if (group.font !== lastFont) {
            ctx.font = group.font;
            lastFont = group.font;
            stateSwitches++;
          }
          if (group.fillStyle !== lastFill) {
            ctx.fillStyle = group.fillStyle;
            lastFill = group.fillStyle;
          }
          if (group.alpha !== lastAlpha) {
            ctx.globalAlpha = group.alpha;
            lastAlpha = group.alpha;
          }
          if (group.baseline !== lastBase) {
            ctx.textBaseline = group.baseline;
            lastBase = group.baseline;
          }
          if (group.align !== lastAlign) {
            ctx.textAlign = group.align;
            lastAlign = group.align;
          }
          const items = group.items;
          for (let i = 0; i < items.length; i += 3) {
            ctx.fillText(items[i], items[i + 1], items[i + 2]);
          }
        }
        ctx.globalAlpha = 1;
        buckets.clear();
        const result = { opCount, stateSwitches };
        opCount = 0;
        return result;
      },

      size() {
        return opCount;
      },
    };
  }

  // ---------------------------------------------------------------------------
  // 4. SURFACE BUDGET (EXPLICIT GPU VRAM TRACKING & DETERMINISTIC LRU EVICTION)
  // Every OffscreenCanvas / <canvas> allocated by CardAtlas, FitStrip, or
  // TileCache registers its byte footprint (w * h * 4). Eviction zeroes canvas
  // dimensions so Chromium and WebKit release GPU backing stores promptly.
  // ---------------------------------------------------------------------------
  function releaseCanvasBackingStore(surface) {
    if (!surface || typeof surface !== "object") return;
    try {
      if ("width" in surface && typeof surface.width === "number") surface.width = 0;
      if ("height" in surface && typeof surface.height === "number") surface.height = 0;
    } catch (_err) {
      // Ignore read-only mock surfaces in non-DOM tests
    }
  }

  function createSurfaceBudget(limits) {
    const caps = {
      atlas: (limits && limits.atlasBytes) || DEFAULT_BUDGET_LIMITS.atlasBytes,
      tile:  (limits && limits.tileBytes)  || DEFAULT_BUDGET_LIMITS.tileBytes,
      fit:   (limits && limits.fitBytes)   || DEFAULT_BUDGET_LIMITS.fitBytes,
    };

    const pools = {
      atlas: { bytes: 0, entries: new Map(), evictions: 0 },
      tile:  { bytes: 0, entries: new Map(), evictions: 0 },
      fit:   { bytes: 0, entries: new Map(), evictions: 0 },
    };

    function getPool(name) {
      const p = pools[name];
      if (!p) throw new Error(`VizDoc SurfaceBudget: unknown pool "${name}"`);
      return p;
    }

    function evictKey(poolName, key) {
      const p = getPool(poolName);
      const rec = p.entries.get(key);
      if (!rec) return false;
      p.entries.delete(key);
      p.bytes = Math.max(0, p.bytes - rec.bytes);
      releaseCanvasBackingStore(rec.surface);
      if (typeof rec.onEvict === "function") rec.onEvict(key, rec);
      return true;
    }

    function enforceCap(poolName, incomingBytes) {
      const p = getPool(poolName);
      const cap = caps[poolName];
      while (p.entries.size > 0 && p.bytes + incomingBytes > cap) {
        const oldestKey = p.entries.keys().next().value;
        evictKey(poolName, oldestKey);
        p.evictions++;
      }
    }

    return {
      caps: Object.freeze({ ...caps }),

      put(poolName, key, surface, bytes, onEvict) {
        const p = getPool(poolName);
        const sz = Math.max(0, Math.round(bytes || 0));
        if (p.entries.has(key)) {
          evictKey(poolName, key);
        }
        if (sz > caps[poolName]) {
          // Single surface exceeds entire pool cap: refuse silently without blowing budget
          releaseCanvasBackingStore(surface);
          return false;
        }
        enforceCap(poolName, sz);
        p.entries.set(key, { key, surface, bytes: sz, onEvict: onEvict || null });
        p.bytes += sz;
        return true;
      },

      get(poolName, key) {
        const p = getPool(poolName);
        const rec = p.entries.get(key);
        if (!rec) return null;
        // Refresh LRU order in O(1)
        p.entries.delete(key);
        p.entries.set(key, rec);
        return rec.surface;
      },

      has(poolName, key) {
        return getPool(poolName).entries.has(key);
      },

      delete(poolName, key) {
        return evictKey(poolName, key);
      },

      clearPool(poolName) {
        const p = getPool(poolName);
        for (const key of Array.from(p.entries.keys())) {
          evictKey(poolName, key);
        }
      },

      clearAll() {
        this.clearPool("atlas");
        this.clearPool("tile");
        this.clearPool("fit");
      },

      stats() {
        return {
          atlasBytes: pools.atlas.bytes,
          tileBytes: pools.tile.bytes,
          fitBytes: pools.fit.bytes,
          totalBytes: pools.atlas.bytes + pools.tile.bytes + pools.fit.bytes,
          atlasCount: pools.atlas.entries.size,
          tileCount: pools.tile.entries.size,
          fitCount: pools.fit.entries.size,
          evictions: pools.atlas.evictions + pools.tile.evictions + pools.fit.evictions,
          caps: { ...caps },
        };
      },
    };
  }

  // ---------------------------------------------------------------------------
  // 5. DISPLAY LIST IR BUILDER (vizdoc-ir/1)
  // Single lazy parse per document producing:
  //   - meta: MetaField[] + document counts
  //   - blocks[]: monotonic non-overlapping DocBlock[] covering lines [1 .. N]
  //   - lineIndex: Float32Array prefix sums for O(log B) line <-> Y mapping
  // ---------------------------------------------------------------------------
  function cleanMdText(raw) {
    return String(raw || "")
      .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
      .replace(/[`*_~]/g, "")
      .trim();
  }

  function inferDocKind(docDesc) {
    if (!docDesc) return "code";
    if (docDesc.kind === "doc" || docDesc.kind === "code" || docDesc.kind === "data") return docDesc.kind;
    const cat = docDesc.cat;
    if (cat === "doc" || (docDesc.doc && docDesc.doc.length > 0)) return "doc";
    if (cat === "data" || docDesc.dat) return "data";
    const ft = String(docDesc.ft || "").toLowerCase();
    if (ft === "markdown" || ft === "md" || ft === "text" || ft === "txt") return "doc";
    if (ft === "json" || ft === "jsonl" || ft === "yaml" || ft === "yml" || ft === "toml" || ft === "csv") return "data";
    return "code";
  }

  function classifyMetaTone(keyLower, val) {
    const vl = String(val || "").toLowerCase();
    if (keyLower === "status" || keyLower === "verdict" || keyLower === "outcome") {
      if (/kept|pass|active|proved|complete|done|accept|approved/.test(vl)) return "ok";
      if (/reject|fail|block|regress|sorry|error/.test(vl)) return "danger";
      if (/draft|pending|inconclusive|partial|warn/.test(vl)) return "warn";
      return "accent";
    }
    if (keyLower === "bead" || keyLower === "issue") return "accent";
    return "neutral";
  }

  function classifyCodeLine(raw, ft) {
    const trimmed = raw.trimStart();
    if (!trimmed) return [0, TINT.PLAIN, false, ""];
    const indent = raw.length - trimmed.length;
    if (
      trimmed.startsWith("//") ||
      trimmed.startsWith("--") ||
      (trimmed.startsWith("#") && (ft === "python" || ft === "shell" || ft === "toml" || ft === "yaml" || ft === "make"))
    ) {
      return [indent, TINT.COMMENT, false, trimmed];
    }
    if (ft === "lean" && /\bsorry\b/.test(trimmed)) {
      return [indent, TINT.ALERT, true, trimmed];
    }
    if (/^(pub(\([^)]*\))?\s+)?(struct|enum|trait|class|interface|type|structure|inductive)\b/.test(trimmed)) {
      return [indent, TINT.TYPE, true, trimmed];
    }
    if (/^(pub(\([^)]*\))?\s+)?(async\s+)?(fn|def|function|theorem|lemma|axiom)\b/.test(trimmed)) {
      return [indent, TINT.FN, true, trimmed];
    }
    if (/^(impl|mod|use|import|from|export|namespace)\b/.test(trimmed)) {
      return [indent, TINT.KEYWORD, false, trimmed];
    }
    if (ft === "toml" && /^\[+[^\]]+\]+/.test(trimmed)) {
      return [indent, TINT.TYPE, true, trimmed];
    }
    if ((ft === "json" || ft === "jsonl" || ft === "yaml" || ft === "toml") && /^("[^"]+"|[A-Za-z0-9_.-]+)\s*[:=]/.test(trimmed)) {
      return [indent, TINT.KEY, false, trimmed];
    }
    return [indent, TINT.PLAIN, false, trimmed];
  }

  function parseMarkdownBlocks(rawLines) {
    const n = rawLines.length;
    const blocks = [];
    const metaFields = [];
    const stats = { headings: 0, tables: 0, codeBlocks: 0, images: 0, symbols: 0, alerts: 0 };

    let idx = 0;

    // YAML Frontmatter
    if (n > 0 && rawLines[0].trim() === "---") {
      let fmEnd = -1;
      for (let j = 1; j < Math.min(n, 90); j++) {
        if (rawLines[j].trim() === "---") {
          fmEnd = j;
          break;
        }
      }
      if (fmEnd > 0) {
        const fmLines = [];
        for (let j = 1; j < fmEnd; j++) {
          const s = rawLines[j].trim();
          if (!s) continue;
          fmLines.push(s);
          const m = s.match(/^([A-Za-z0-9_-]+):\s*(.+)$/);
          if (m) {
            const k = m[1].trim();
            const kl = k.toLowerCase();
            const v = m[2].trim().replace(/^['"]|['"]$/g, "");
            if (v && IMPORTANT_FM_KEYS.includes(kl)) {
              metaFields.push({ key: k, value: v, tone: classifyMetaTone(kl, v) });
            }
          }
        }
        blocks.push({
          kind: "fm",
          l0: 1,
          l1: fmEnd + 1,
          weight: 5,
          baseH: Math.max(20, Math.min(72, 16 + Math.min(4, metaFields.length || fmLines.length) * 11)),
          fields: metaFields.slice(0, 8),
          lines: fmLines,
          text: metaFields.slice(0, 3).map((x) => `${x.key}: ${x.value}`).join(" · ") || "frontmatter",
        });
        idx = fmEnd + 1;
      }
    }

    let inCode = false;
    let codeLang = "";
    let codeL0 = 1;
    let codeLines = [];

    let paraL0 = 0;
    let paraLines = [];

    let listL0 = 0;
    let listItems = [];

    let quoteL0 = 0;
    let quoteLines = [];

    let tableL0 = 0;
    let tableRows = [];

    let spacerL0 = 0;

    function flushSpacer(endLn) {
      if (spacerL0 > 0 && endLn >= spacerL0) {
        const cnt = endLn - spacerL0 + 1;
        blocks.push({
          kind: "spacer",
          l0: spacerL0,
          l1: endLn,
          weight: 0,
          baseH: Math.min(18, 5 + cnt * 2),
        });
        spacerL0 = 0;
      }
    }

    function flushPara(endLn) {
      if (!paraLines.length) return;
      blocks.push({
        kind: "para",
        l0: paraL0,
        l1: Math.max(paraL0, endLn),
        weight: 3,
        baseH: Math.max(14, paraLines.length * 13.5 + 4),
        lines: paraLines,
        text: paraLines[0] || "",
      });
      paraLines = [];
      paraL0 = 0;
    }

    function flushList(endLn) {
      if (!listItems.length) return;
      blocks.push({
        kind: "list",
        l0: listL0,
        l1: Math.max(listL0, endLn),
        weight: 3,
        baseH: Math.max(14, listItems.length * 13.5 + 4),
        lines: listItems,
        text: listItems[0] || "",
      });
      listItems = [];
      listL0 = 0;
    }

    function flushQuote(endLn) {
      if (!quoteLines.length) return;
      blocks.push({
        kind: "quote",
        l0: quoteL0,
        l1: Math.max(quoteL0, endLn),
        weight: 3,
        baseH: Math.max(16, quoteLines.length * 13.5 + 6),
        lines: quoteLines,
        text: quoteLines[0] || "",
      });
      quoteLines = [];
      quoteL0 = 0;
    }

    function flushTable(endLn) {
      if (!tableRows.length) return;
      const parsedRows = [];
      let maxCols = 2;
      for (let r = 0; r < tableRows.length; r++) {
        const raw = tableRows[r];
        if (/^\|?[\s:|-]+\|?$/.test(raw) && raw.includes("-")) continue;
        const cells = raw.replace(/^\||\|$/g, "").split("|").map((c) => cleanMdText(c));
        if (cells.length > maxCols) maxCols = cells.length;
        parsedRows.push(cells);
      }
      const nRows = Math.max(1, parsedRows.length);
      stats.tables++;
      blocks.push({
        kind: "table",
        l0: tableL0,
        l1: Math.max(tableL0, endLn),
        weight: 6,
        cols: Math.min(8, maxCols),
        rows: parsedRows,
        text: (parsedRows[0] || []).filter(Boolean).slice(0, 4).join(" | ") || "table",
        baseH: Math.max(22, nRows * 14.5 + 8),
      });
      tableRows = [];
      tableL0 = 0;
    }

    function flushAll(endLn) {
      flushPara(endLn);
      flushList(endLn);
      flushQuote(endLn);
      flushTable(endLn);
    }

    for (; idx < n; idx++) {
      const raw = rawLines[idx];
      const ln = idx + 1;
      const t = raw.trim();

      if (t.startsWith("```") || t.startsWith("~~~")) {
        if (!inCode) {
          flushAll(ln - 1);
          flushSpacer(ln - 1);
          inCode = true;
          codeL0 = ln;
          codeLang = t.slice(3).trim().toLowerCase() || "code";
          codeLines = [];
        } else {
          inCode = false;
          if (codeLang === "mermaid") {
            stats.images++;
            blocks.push({
              kind: "diagram",
              l0: codeL0,
              l1: ln,
              weight: 7,
              lang: "mermaid",
              text: "mermaid diagram",
              lines: codeLines,
              baseH: Math.max(36, Math.min(120, 26 + codeLines.length * 6)),
            });
          } else {
            stats.codeBlocks++;
            const classified = codeLines.map((cl) => classifyCodeLine(cl, codeLang));
            blocks.push({
              kind: "code_fence",
              l0: codeL0,
              l1: ln,
              weight: 4,
              lang: codeLang,
              lines: classified,
              text: codeLines[0] ? codeLines[0].trim() : codeLang,
              baseH: Math.max(20, Math.max(1, codeLines.length) * 12.5 + 10),
            });
          }
          codeLines = [];
          codeLang = "";
        }
        continue;
      }

      if (inCode) {
        codeLines.push(raw);
        continue;
      }

      if (!t || (t.startsWith("<!--") && t.endsWith("-->"))) {
        flushAll(ln - 1);
        if (spacerL0 === 0) spacerL0 = ln;
        continue;
      }

      flushSpacer(ln - 1);

      if (/^([-*_]){3,}$/.test(t)) {
        flushAll(ln - 1);
        blocks.push({ kind: "hr", l0: ln, l1: ln, weight: 1, baseH: 10 });
        continue;
      }

      const hm = t.match(/^(#{1,4})\s+(.+)$/);
      if (hm) {
        flushAll(ln - 1);
        const lvl = hm[1].length;
        const txt = cleanMdText(hm[2]);
        stats.headings++;
        blocks.push({
          kind: `h${lvl}`,
          level: lvl,
          l0: ln,
          l1: ln,
          weight: lvl === 1 ? 10 : lvl === 2 ? 9 : 8,
          text: txt,
          baseH: lvl === 1 ? 30 : lvl === 2 ? 23 : lvl === 3 ? 19 : 16,
        });
        continue;
      }

      if (t.startsWith("![")) {
        flushAll(ln - 1);
        const m = t.match(/^!\[([^\]]*)\]/);
        stats.images++;
        blocks.push({
          kind: "diagram",
          l0: ln,
          l1: ln,
          weight: 7,
          lang: "image",
          text: (m && m[1]) || "image",
          baseH: 48,
        });
        continue;
      }

      if (t.startsWith("|") && t.includes("|", 1)) {
        flushPara(ln - 1);
        flushList(ln - 1);
        flushQuote(ln - 1);
        if (!tableL0) tableL0 = ln;
        tableRows.push(t);
        continue;
      }
      flushTable(ln - 1);

      if (t.startsWith(">")) {
        flushPara(ln - 1);
        flushList(ln - 1);
        if (!quoteL0) quoteL0 = ln;
        quoteLines.push(cleanMdText(t.replace(/^>\s?/, "")));
        continue;
      }
      flushQuote(ln - 1);

      const lm = t.match(/^([-*+]|\d+\.)\s+(.+)$/);
      if (lm) {
        flushPara(ln - 1);
        if (!listL0) listL0 = ln;
        listItems.push(cleanMdText(lm[2]));
        continue;
      }
      flushList(ln - 1);

      if (!paraL0) paraL0 = ln;
      paraLines.push(cleanMdText(t));
    }

    flushAll(n);
    flushSpacer(n);
    if (inCode) {
      stats.codeBlocks++;
      blocks.push({
        kind: codeLang === "mermaid" ? "diagram" : "code_fence",
        l0: codeL0,
        l1: n,
        weight: codeLang === "mermaid" ? 7 : 4,
        lang: codeLang || "code",
        lines: codeLang === "mermaid" ? codeLines : codeLines.map((cl) => classifyCodeLine(cl, codeLang)),
        text: codeLines[0] ? codeLines[0].trim() : codeLang,
        baseH: Math.max(20, Math.max(1, codeLines.length) * 12.5 + 10),
      });
    }

    return { blocks, metaFields, stats };
  }

  function parseCodeOrDataBlocks(rawLines, kind, ft) {
    const n = rawLines.length;
    const blocks = [];
    const metaFields = [];
    const stats = { headings: 0, tables: 0, codeBlocks: 0, images: 0, symbols: 0, alerts: 0 };

    for (let start = 0; start < n; start += CODE_RUN_BLOCK_LINES) {
      const end = Math.min(n, start + CODE_RUN_BLOCK_LINES);
      const classified = new Array(end - start);
      let hasLandmark = false;
      let hasAlert = false;
      let landmarkText = "";

      for (let i = start; i < end; i++) {
        const entry = classifyCodeLine(rawLines[i], ft);
        classified[i - start] = entry;
        if (entry[2]) {
          hasLandmark = true;
          stats.symbols++;
          if (!landmarkText) landmarkText = entry[3];
        }
        if (entry[1] === TINT.ALERT) {
          hasAlert = true;
          stats.alerts++;
        }
      }

      blocks.push({
        kind: kind === "data" ? "data_run" : "code_run",
        l0: start + 1,
        l1: end,
        weight: hasAlert ? 10 : hasLandmark ? 7 : 3,
        lang: ft || kind,
        lines: classified,
        text: landmarkText || (classified[0] ? classified[0][3] : ""),
        hasLandmark,
        hasAlert,
        baseH: (end - start) * 12.5,
      });
    }

    return { blocks, metaFields, stats };
  }

  function buildCoarseFallbackBlocks(docDesc, kind) {
    const totalLines = Math.max(1, (docDesc && docDesc.loc) || 1);
    const blocks = [];
    const metaFields = [];
    const stats = { headings: 0, tables: 0, codeBlocks: 0, images: 0, symbols: (docDesc && docDesc.sc) || 0, alerts: 0 };

    if (kind === "doc" && docDesc && Array.isArray(docDesc.doc) && docDesc.doc.length > 0) {
      const kindMap = { 0: "h1", 1: "h2", 2: "h3", 3: "para", 4: "code_fence", 5: "table", 6: "list", 7: "diagram", 8: "fm" };
      const weightMap = { 0: 10, 1: 9, 2: 8, 3: 3, 4: 4, 5: 6, 6: 3, 7: 7, 8: 5 };
      const sorted = docDesc.doc.slice().sort((a, b) => a[1] - b[1]);
      let cursor = 1;

      for (let i = 0; i < sorted.length; i++) {
        const [bt, rawL0, rawL1, txt] = sorted[i];
        const l0 = Math.max(cursor, Math.min(totalLines, rawL0 || cursor));
        const l1 = Math.max(l0, Math.min(totalLines, rawL1 || l0));
        if (l0 > cursor) {
          blocks.push({
            kind: "para",
            l0: cursor,
            l1: l0 - 1,
            weight: 2,
            lines: [],
            text: "",
            baseH: Math.max(14, (l0 - cursor) * 13.0),
          });
        }
        const bk = kindMap[bt] || "para";
        if (bt <= 2) stats.headings++;
        if (bt === 5) stats.tables++;
        if (bt === 4) stats.codeBlocks++;
        if (bt === 7) stats.images++;
        blocks.push({
          kind: bk,
          level: bt <= 2 ? bt + 1 : undefined,
          l0,
          l1,
          weight: weightMap[bt] || 3,
          text: txt || "",
          lines: txt ? [txt] : [],
          baseH: bt === 0 ? 30 : bt === 1 ? 23 : bt === 2 ? 19 : Math.max(16, (l1 - l0 + 1) * 13.0),
        });
        cursor = l1 + 1;
      }
      if (cursor <= totalLines) {
        blocks.push({
          kind: "para",
          l0: cursor,
          l1: totalLines,
          weight: 2,
          lines: [],
          text: "",
          baseH: Math.max(14, (totalLines - cursor + 1) * 13.0),
        });
      }
    } else if (docDesc && Array.isArray(docDesc.syms) && docDesc.syms.length > 0) {
      const sorted = docDesc.syms.slice().sort((a, b) => a[1] - b[1]);
      let cursor = 1;
      for (let i = 0; i < sorted.length; i++) {
        const [code, rawL0, rawL1, name] = sorted[i];
        const l0 = Math.max(cursor, Math.min(totalLines, rawL0 || cursor));
        const l1 = Math.max(l0, Math.min(totalLines, rawL1 || l0));
        if (l0 > cursor) {
          blocks.push({
            kind: "code_run",
            l0: cursor,
            l1: l0 - 1,
            weight: 2,
            lines: [],
            text: "",
            hasLandmark: false,
            baseH: (l0 - cursor) * 12.5,
          });
        }
        blocks.push({
          kind: "code_run",
          l0,
          l1,
          weight: code === 0 || (docDesc.isDag && code === 4) ? 8 : 5,
          lines: [],
          text: name || "",
          symCode: code,
          hasLandmark: true,
          hasAlert: !!(docDesc.isDag && code === 4),
          baseH: Math.max(14, (l1 - l0 + 1) * 12.5),
        });
        cursor = l1 + 1;
      }
      if (cursor <= totalLines) {
        blocks.push({
          kind: "code_run",
          l0: cursor,
          l1: totalLines,
          weight: 2,
          lines: [],
          text: "",
          hasLandmark: false,
          baseH: (totalLines - cursor + 1) * 12.5,
        });
      }
    } else {
      blocks.push({
        kind: kind === "doc" ? "para" : kind === "data" ? "data_run" : "code_run",
        l0: 1,
        l1: totalLines,
        weight: 2,
        lines: [],
        text: (docDesc && (docDesc.lead || docDesc.name || docDesc.n)) || "",
        baseH: Math.max(24, totalLines * 12.5),
      });
    }

    return { blocks, metaFields, stats, totalLines };
  }

  function buildLineIndex(blocks) {
    const n = blocks.length;
    const prefix = new Float32Array(n + 1);
    let acc = 0;
    for (let i = 0; i < n; i++) {
      prefix[i] = acc;
      acc += Math.max(1, blocks[i].baseH || 12);
    }
    prefix[n] = acc;
    return { prefix, totalBaseH: Math.max(1, acc) };
  }

  function buildDisplayList(docDesc, rawText) {
    const t0 = typeof performance !== "undefined" && performance.now ? performance.now() : Date.now();
    const desc = docDesc || {};
    const kind = inferDocKind(desc);
    const ft = String(desc.ft || (kind === "doc" ? "markdown" : kind)).toLowerCase();
    const hasRaw = typeof rawText === "string" && rawText.length > 0;

    let parsed;
    let totalLines;
    let byteLen;

    if (hasRaw) {
      const normalized = rawText.indexOf("\r") >= 0 ? rawText.replace(/\r\n/g, "\n") : rawText;
      const rawLines = normalized.split("\n");
      totalLines = Math.max(1, rawLines.length);
      byteLen = rawText.length;
      parsed = kind === "doc" ? parseMarkdownBlocks(rawLines) : parseCodeOrDataBlocks(rawLines, kind, ft);
    } else {
      parsed = buildCoarseFallbackBlocks(desc, kind);
      totalLines = parsed.totalLines;
      byteLen = desc.bytes || desc.b || 0;
    }

    const blocks = parsed.blocks;
    if (blocks.length === 0) {
      blocks.push({ kind: "spacer", l0: 1, l1: totalLines, weight: 0, baseH: 20 });
    }

    const { prefix: lineIndex, totalBaseH } = buildLineIndex(blocks);
    const parseMs = (typeof performance !== "undefined" && performance.now ? performance.now() : Date.now()) - t0;

    const dl = {
      schema: SCHEMA_VERSION,
      complete: hasRaw,
      docId: desc.id != null ? String(desc.id) : String(desc.p || desc.path || desc.n || desc.name || "doc"),
      kind,
      ft,
      totalLines,
      totalBaseH,
      parseMs,
      meta: {
        name: desc.name || desc.n || "",
        path: desc.path || desc.p || "",
        kind,
        ft,
        totalLines,
        byteLen,
        fields: parsed.metaFields,
        stats: parsed.stats,
      },
      blocks,
      lineIndex,

      // O(log B) mapping: 1-based source line -> virtual Y pixel at given zoom
      lineToY(line, zoom) {
        const z = typeof zoom === "number" && zoom > 0 ? zoom : 1;
        const n = blocks.length;
        if (n === 0) return 0;
        const ln = Math.max(1, Math.min(totalLines, line));
        let lo = 0;
        let hi = n - 1;
        while (lo < hi) {
          const mid = (lo + hi) >> 1;
          if (blocks[mid].l1 < ln) lo = mid + 1;
          else hi = mid;
        }
        const b = blocks[lo];
        const y0 = lineIndex[lo];
        const bH = lineIndex[lo + 1] - y0;
        const span = Math.max(1, b.l1 - b.l0 + 1);
        const frac = Math.max(0, Math.min(1, (ln - b.l0) / span));
        return (y0 + frac * bH) * z;
      },

      // O(log B) mapping: virtual Y pixel at given zoom -> 1-based source line (float)
      yToLine(y, zoom) {
        const z = typeof zoom === "number" && zoom > 0 ? zoom : 1;
        const n = blocks.length;
        if (n === 0) return 1;
        const baseY = Math.max(0, Math.min(totalBaseH, y / z));
        let lo = 0;
        let hi = n - 1;
        while (lo < hi) {
          const mid = (lo + hi) >> 1;
          if (lineIndex[mid + 1] <= baseY) lo = mid + 1;
          else hi = mid;
        }
        const b = blocks[lo];
        const y0 = lineIndex[lo];
        const bH = Math.max(0.001, lineIndex[lo + 1] - y0);
        const frac = Math.max(0, Math.min(1, (baseY - y0) / bH));
        const span = Math.max(1, b.l1 - b.l0 + 1);
        return Math.max(1, Math.min(totalLines, b.l0 + frac * span));
      },

      // O(log B) block slice intersecting [y0, y1] at zoom (for virtualized TileRibbon)
      findBlockRangeForY(y0, y1, zoom) {
        const z = typeof zoom === "number" && zoom > 0 ? zoom : 1;
        const n = blocks.length;
        if (n === 0) return [0, -1];
        const by0 = Math.max(0, y0 / z);
        const by1 = Math.max(by0, y1 / z);

        let lo = 0;
        let hi = n - 1;
        while (lo < hi) {
          const mid = (lo + hi) >> 1;
          if (lineIndex[mid + 1] <= by0) lo = mid + 1;
          else hi = mid;
        }
        const startIdx = lo;

        lo = startIdx;
        hi = n - 1;
        while (lo < hi) {
          const mid = (lo + hi + 1) >> 1;
          if (lineIndex[mid] < by1) lo = mid;
          else hi = mid - 1;
        }
        return [startIdx, Math.max(startIdx, lo)];
      },
    };

    return dl;
  }

  // ---------------------------------------------------------------------------
  // 6. ZOOM BUCKETING & DOM READER HELPERS (WEBKIT-SAFE CHUNKING + SECTIONS)
  // ---------------------------------------------------------------------------
  function quantizeZoomBucket(zoom) {
    const z = Math.max(0.05, zoom || 1);
    return Math.round(Math.log(z) / Math.log(ZOOM_BUCKET_RATIO));
  }

  function zoomForBucket(bucket) {
    return Math.pow(ZOOM_BUCKET_RATIO, bucket);
  }

  function selectMipStep(scaleFactor) {
    const s = Math.max(0.5, scaleFactor || 1);
    for (let i = 0; i < MIP_STEPS.length; i++) {
      if (s <= MIP_STEPS[i] * 1.08) return MIP_STEPS[i];
    }
    return MIP_STEPS[MIP_STEPS.length - 1];
  }

  // Split text into WebKit-safe UTF-16 bounded chunks (<= 65,536 code units),
  // preferring newline boundaries and never splitting a UTF-16 surrogate pair.
  function splitTextChunks(text, maxCodeUnits) {
    const s = String(text || "");
    const maxLen = Math.max(1024, maxCodeUnits || TEXT_NODE_MAX_LENGTH);
    if (s.length <= maxLen) return [s];

    const out = [];
    let pos = 0;
    while (pos < s.length) {
      let end = Math.min(s.length, pos + maxLen);
      if (end < s.length) {
        // Prefer cutting cleanly right after the last newline inside the window
        const nl = s.lastIndexOf("\n", end - 1);
        if (nl >= pos) {
          end = nl + 1;
        } else {
          // Avoid splitting a UTF-16 high/low surrogate pair
          const prevCode = s.charCodeAt(end - 1);
          if (prevCode >= 0xd800 && prevCode <= 0xdbff && end < s.length) {
            end -= 1;
          }
        }
      }
      if (end <= pos) end = Math.min(s.length, pos + maxLen);
      out.push(s.slice(pos, end));
      pos = end;
    }
    return out;
  }

  // Partition Markdown DisplayList blocks into ~128-line content-visibility: auto
  // sections with deterministic intrinsic height estimates.
  function groupMarkdownSections(displayList, targetLines) {
    const blocks = (displayList && displayList.blocks) || [];
    const target = Math.max(16, targetLines || MARKDOWN_SECTION_LINES);
    const sections = [];
    if (blocks.length === 0) return sections;

    let startIdx = 0;
    let secL0 = blocks[0].l0;
    let estPx = 0;

    for (let i = 0; i < blocks.length; i++) {
      const b = blocks[i];
      estPx += Math.max(14, (b.baseH || 14) * 1.45);
      const span = b.l1 - secL0 + 1;
      const nextIsHeading = i + 1 < blocks.length && (blocks[i + 1].kind === "h1" || blocks[i + 1].kind === "h2");
      const shouldBreak = i === blocks.length - 1 || span >= target || (span >= target * 0.6 && nextIsHeading);
      if (shouldBreak) {
        sections.push({
          startIdx,
          endIdx: i,
          l0: secL0,
          l1: b.l1,
          estHeightPx: Math.max(48, Math.round(estPx)),
        });
        if (i + 1 < blocks.length) {
          startIdx = i + 1;
          secL0 = blocks[i + 1].l0;
          estPx = 0;
        }
      }
    }
    return sections;
  }

  // ---------------------------------------------------------------------------
  // 7. VIZDOC REGISTRY (SHARED CACHE, BUDGET & TELEMETRY COORDINATOR)
  // ---------------------------------------------------------------------------
  function createRegistry(opts) {
    const budget = createSurfaceBudget(opts && opts.budgetLimits);
    const maxDisplayLists = (opts && opts.maxDisplayLists) || MAX_DISPLAY_LISTS;
    const displayLists = new Map();
    const telemetry = {
      displayListHits: 0,
      displayListMisses: 0,
      lastParseMs: 0,
      fitRasterMs: 0,
      fitHits: 0,
      fitMisses: 0,
      tileRasterMs: 0,
      tileHits: 0,
      tileMisses: 0,
      atlasRasterMs: 0,
      atlasHits: 0,
      atlasMisses: 0,
    };

    function getDisplayList(docDesc, rawText) {
      const id = docDesc && docDesc.id != null ? String(docDesc.id) : String((docDesc && (docDesc.p || docDesc.path || docDesc.n || docDesc.name)) || "doc");
      const hasRaw = typeof rawText === "string" && rawText.length > 0;
      const stamp = hasRaw ? `full:${rawText.length}` : `coarse:${(docDesc && docDesc.loc) || 0}`;
      const key = `${id}|${stamp}`;

      const cached = displayLists.get(key);
      if (cached) {
        displayLists.delete(key);
        displayLists.set(key, cached);
        telemetry.displayListHits++;
        return cached;
      }

      const dl = buildDisplayList(docDesc, rawText);
      telemetry.displayListMisses++;
      telemetry.lastParseMs = dl.parseMs;

      while (displayLists.size >= maxDisplayLists) {
        const oldest = displayLists.keys().next().value;
        displayLists.delete(oldest);
      }
      displayLists.set(key, dl);
      return dl;
    }

    return {
      budget,
      telemetry,
      getDisplayList,

      getTelemetry() {
        return {
          ...telemetry,
          displayListCount: displayLists.size,
          budget: budget.stats(),
        };
      },

      clear() {
        displayLists.clear();
        budget.clearAll();
      },
    };
  }

  // ---------------------------------------------------------------------------
  // PUBLIC EXPORT (Browser global window.VizDoc + Node CommonJS module.exports)
  // ---------------------------------------------------------------------------
  const VizDoc = {
    SCHEMA_VERSION,
    TEXT_NODE_MAX_LENGTH,
    SYNTAX_HIGHLIGHT_MAX_BYTES,
    MARKDOWN_SECTION_LINES,
    TILE_CSS_HEIGHT,
    MAX_CACHED_TILES,
    MAX_DISPLAY_LISTS,
    DEFAULT_BUDGET_LIMITS,
    MIP_STEPS,
    ZOOM_BUCKET_RATIO,
    ELEMENT_CLASSES,
    LOD_PRESETS,
    TINT,
    metrics: sharedMetrics,
    createLodPolicy,
    createTextMetricsCache,
    createDrawBatch,
    createSurfaceBudget,
    buildDisplayList,
    createRegistry,
    quantizeZoomBucket,
    zoomForBucket,
    selectMipStep,
    splitTextChunks,
    groupMarkdownSections,
  };

  if (typeof module !== "undefined" && module.exports) {
    module.exports = VizDoc;
  }
  if (global && typeof global === "object") {
    global.VizDoc = VizDoc;
  }
})(typeof globalThis !== "undefined" ? globalThis : typeof window !== "undefined" ? window : this);

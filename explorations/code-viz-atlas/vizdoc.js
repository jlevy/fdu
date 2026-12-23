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
  // 7. CANVAS SURFACE FACTORY & THEME PALETTE HELPERS
  // OffscreenCanvas preferred with safe HTMLCanvasElement fallback for WebKit.
  // ---------------------------------------------------------------------------
  function createSurfaceCanvas(widthPx, heightPx, customFactory) {
    const w = Math.max(1, Math.round(widthPx || 1));
    const h = Math.max(1, Math.round(heightPx || 1));
    if (typeof customFactory === "function") return customFactory(w, h);
    if (typeof OffscreenCanvas !== "undefined") {
      try {
        const oc = new OffscreenCanvas(w, h);
        if (oc.getContext("2d")) return oc;
      } catch (_err) {
        // Fall back to regular canvas element
      }
    }
    if (typeof document !== "undefined" && document.createElement) {
      const c = document.createElement("canvas");
      c.width = w;
      c.height = h;
      return c;
    }
    return null;
  }

  function hexAlpha(hex, alpha) {
    const h = String(hex || "#64748b").replace("#", "");
    const full = h.length === 3 ? h[0] + h[0] + h[1] + h[1] + h[2] + h[2] : h;
    const n = parseInt(full, 16);
    if (Number.isNaN(n)) return `rgba(100,116,139,${alpha})`;
    return `rgba(${(n >> 16) & 255},${(n >> 8) & 255},${n & 255},${alpha})`;
  }

  function resolveTheme(pal) {
    const isDark = !!(pal && pal.isDark);
    return {
      isDark,
      themeKey: isDark ? "dark" : "light",
      fontSans: (pal && pal.fontSans) || 'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif',
      fontSerif: (pal && pal.fontSerif) || '"PT Serif", Georgia, serif',
      fontMono: (pal && pal.fontMono) || 'ui-monospace, "SF Mono", Menlo, monospace',
      surface: (pal && pal.surface) || (isDark ? "#1f232d" : "#ffffff"),
      bg: (pal && pal.bg) || (isDark ? "#15171e" : "#f8fafc"),
      border: (pal && pal.border) || (isDark ? "#373d48" : "#cbd5e1"),
      borderStrong: (pal && pal.borderStrong) || (isDark ? "#49515f" : "#94a3b8"),
      text: (pal && pal.text) || (isDark ? "#e7ebef" : "#16161a"),
      textMeta: (pal && pal.textMeta) || (isDark ? "#b9c0cb" : "#3b3b42"),
      textMuted: (pal && pal.textMuted) || (isDark ? "#a4acb7" : "#64748b"),
      accent: (pal && pal.accent) || (isDark ? "#68b5f8" : "#1474b8"),
      statusError: (pal && pal.statusError) || (isDark ? "#ff7064" : "#dc2828"),
      ftMdBg: (pal && pal.ftMdBg) || (isDark ? "#202e3c" : "#edf2f8"),
      ftMdBorder: (pal && pal.ftMdBorder) || (isDark ? "#3f5263" : "#c3d1df"),
      inkStrong: isDark ? "#e7ebef" : "#121212",
      inkMid: isDark ? "#bcc4d0" : "#384252",
      inkBody: isDark ? "rgba(226,232,240,0.72)" : "rgba(28,36,48,0.68)",
      inkSketch: isDark ? "rgba(231,235,239,0.22)" : "rgba(18,18,18,0.18)",
      codeBg: isDark ? "#262b36" : "#f1f4f8",
      tintColors: isDark
        ? ["#c8d0dc", "#7c8899", "#b99ff5", "#81bbf2", "#f1807d", "#81bbf2", "#ff7064"]
        : ["#2d3748", "#6b7685", "#6b35b6", "#245d8f", "#b92733", "#1e5686", "#dc2828"],
    };
  }

  function formatCompact(n) {
    if (n >= 1e6) return `${(n / 1e6).toFixed(1)}M`;
    if (n >= 1000) return `${(n / 1000).toFixed(1)}k`;
    return String(n);
  }

  function drawFoldedPage(ctx, x, y, w, h, fold) {
    const f = Math.min(fold, w * 0.35, h * 0.25);
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.lineTo(x + w - f, y);
    ctx.lineTo(x + w, y + f);
    ctx.lineTo(x + w, y + h);
    ctx.lineTo(x, y + h);
    ctx.closePath();
  }

  // ---------------------------------------------------------------------------
  // 8. L1: CARD ATLAS (SHARED MIP-CACHED GPU TEXTURE PAGES FOR CONTACT SHEETS)
  // Packs contact-sheet card thumbnails into 1024x1024 device-px AtlasPages
  // managed by SurfaceBudget ("atlas" pool, <= 64 MiB default). Supports
  // quantized MipSteps, instant fallback blitting on zoom, and 6ms idle slicing.
  // ---------------------------------------------------------------------------
  function createCardAtlas(budget, telemetry, opts) {
    const pageSize = Math.max(256, Math.min(2048, (opts && opts.pageSize) || 1024));
    const frameBudgetMs = (opts && opts.frameBudgetMs) || 6.0;
    const surfaceFactory = opts && opts.surfaceFactory;

    let pageSeq = 0;
    const pages = new Map();       // pageKey -> { key, canvas, ctx, shelfX, shelfY, shelfH, slotKeys: Set }
    const slots = new Map();       // cacheKey -> { pageKey, x, y, w, h, cssW, cssH, mipStep, docKey }
    const docFallbacks = new Map(); // docKey -> cacheKey (most recent rendered slot for instant zoom fallback)
    const pendingQueue = new Map(); // cacheKey -> { docKey, cssW, cssH, mipStep, dpr, drawBaseFn, onDirty }

    let activePageKey = null;
    let frameStartMs = 0;
    let frameRastered = 0;
    let pumpScheduled = false;

    function nowMs() {
      return typeof performance !== "undefined" && performance.now ? performance.now() : Date.now();
    }

    function onPageEvicted(pageKey) {
      const page = pages.get(pageKey);
      if (!page) return;
      for (const sk of page.slotKeys) {
        const rec = slots.get(sk);
        slots.delete(sk);
        if (rec && docFallbacks.get(rec.docKey) === sk) {
          docFallbacks.delete(rec.docKey);
        }
      }
      pages.delete(pageKey);
      if (activePageKey === pageKey) activePageKey = null;
    }

    function allocatePage() {
      const canvas = createSurfaceCanvas(pageSize, pageSize, surfaceFactory);
      if (!canvas) return null;
      const ctx = canvas.getContext("2d");
      if (!ctx) return null;
      const pageKey = `atlas-p${++pageSeq}`;
      const bytes = pageSize * pageSize * 4;
      const page = {
        key: pageKey,
        canvas,
        ctx,
        shelfX: 1,
        shelfY: 1,
        shelfH: 0,
        slotKeys: new Set(),
      };
      pages.set(pageKey, page);
      const ok = budget.put("atlas", pageKey, canvas, bytes, () => onPageEvicted(pageKey));
      if (!ok) {
        pages.delete(pageKey);
        return null;
      }
      activePageKey = pageKey;
      return page;
    }

    function allocateSlot(slotW, slotH) {
      const wPx = Math.min(pageSize - 2, Math.max(8, Math.ceil(slotW)));
      const hPx = Math.min(pageSize - 2, Math.max(8, Math.ceil(slotH)));
      let page = activePageKey ? pages.get(activePageKey) : null;

      if (page) {
        if (page.shelfX + wPx + 1 > pageSize) {
          page.shelfX = 1;
          page.shelfY += page.shelfH + 1;
          page.shelfH = 0;
        }
        if (page.shelfY + hPx + 1 > pageSize) {
          page = null;
        }
      }
      if (!page) {
        page = allocatePage();
        if (!page) return null;
      }

      const x = page.shelfX;
      const y = page.shelfY;
      page.shelfX += wPx + 1;
      if (hPx > page.shelfH) page.shelfH = hPx;
      return { page, x, y, w: wPx, h: hPx };
    }

    function rasterSlot(cacheKey, docKey, cssW, cssH, mipStep, dpr, drawBaseFn) {
      const scale = mipStep * dpr;
      const wPx = Math.min(pageSize - 2, Math.max(8, Math.ceil(cssW * scale)));
      const hPx = Math.min(pageSize - 2, Math.max(8, Math.ceil(cssH * scale)));
      const alloc = allocateSlot(wPx, hPx);
      if (!alloc) return null;

      const t0 = nowMs();
      const sCtx = alloc.page.ctx;
      sCtx.save();
      sCtx.setTransform(1, 0, 0, 1, 0, 0);
      sCtx.clearRect(alloc.x, alloc.y, alloc.w, alloc.h);
      sCtx.beginPath();
      sCtx.rect(alloc.x, alloc.y, alloc.w, alloc.h);
      sCtx.clip();
      const sx = alloc.w / Math.max(1, cssW);
      const sy = alloc.h / Math.max(1, cssH);
      sCtx.setTransform(sx, 0, 0, sy, alloc.x, alloc.y);
      drawBaseFn(sCtx, cssW, cssH, mipStep);
      sCtx.restore();

      const slot = {
        pageKey: alloc.page.key,
        x: alloc.x,
        y: alloc.y,
        w: alloc.w,
        h: alloc.h,
        cssW,
        cssH,
        mipStep,
        docKey,
      };
      alloc.page.slotKeys.add(cacheKey);
      slots.set(cacheKey, slot);
      docFallbacks.set(docKey, cacheKey);

      if (telemetry) {
        telemetry.atlasMisses++;
        telemetry.atlasRasterMs += nowMs() - t0;
      }
      return slot;
    }

    function schedulePump() {
      if (pumpScheduled || pendingQueue.size === 0) return;
      const raf = typeof requestAnimationFrame === "function" ? requestAnimationFrame : null;
      if (!raf) return;
      pumpScheduled = true;
      raf(() => {
        pumpScheduled = false;
        const start = nowMs();
        const dirtyCallbacks = new Set();
        while (pendingQueue.size > 0 && nowMs() - start < frameBudgetMs) {
          const entry = pendingQueue.entries().next().value;
          const [ck, job] = entry;
          pendingQueue.delete(ck);
          if (!slots.has(ck)) {
            rasterSlot(ck, job.docKey, job.cssW, job.cssH, job.mipStep, job.dpr, job.drawBaseFn);
            if (typeof job.onDirty === "function") dirtyCallbacks.add(job.onDirty);
          }
        }
        for (const cb of dirtyCallbacks) cb();
        if (pendingQueue.size > 0) schedulePump();
      });
    }

    return {
      pageSize,

      beginFrame() {
        frameStartMs = nowMs();
        frameRastered = 0;
      },

      drawCard(ctx, destX, destY, destW, destH, docKey, mipStep, cacheKey, dpr, drawBaseFn, onDirty) {
        const hit = slots.get(cacheKey);
        if (hit) {
          const page = pages.get(hit.pageKey);
          if (page) {
            budget.get("atlas", hit.pageKey); // Touch page LRU
            ctx.drawImage(page.canvas, hit.x, hit.y, hit.w, hit.h, destX, destY, destW, destH);
            if (telemetry) telemetry.atlasHits++;
            return true;
          }
          slots.delete(cacheKey);
        }

        const withinBudget = nowMs() - frameStartMs < frameBudgetMs || frameRastered < 4;
        if (withinBudget) {
          const created = rasterSlot(cacheKey, docKey, destW, destH, mipStep, dpr, drawBaseFn);
          frameRastered++;
          if (created) {
            const page = pages.get(created.pageKey);
            if (page) {
              ctx.drawImage(page.canvas, created.x, created.y, created.w, created.h, destX, destY, destW, destH);
              return true;
            }
          }
        }

        // Over per-frame raster slice: blit best fallback mip slot if cached and queue target mip!
        const fbKey = docFallbacks.get(docKey);
        const fbSlot = fbKey ? slots.get(fbKey) : null;
        if (fbSlot) {
          const fbPage = pages.get(fbSlot.pageKey);
          if (fbPage) {
            ctx.drawImage(fbPage.canvas, fbSlot.x, fbSlot.y, fbSlot.w, fbSlot.h, destX, destY, destW, destH);
          }
        } else {
          // Cold fallback: draw synchronously so card never appears blank on first paint
          ctx.save();
          ctx.translate(destX, destY);
          drawBaseFn(ctx, destW, destH, mipStep);
          ctx.restore();
        }

        if (!pendingQueue.has(cacheKey)) {
          pendingQueue.set(cacheKey, { docKey, cssW: destW, cssH: destH, mipStep, dpr, drawBaseFn, onDirty });
          schedulePump();
        }
        return false;
      },

      invalidate() {
        pendingQueue.clear();
        budget.clearPool("atlas");
        pages.clear();
        slots.clear();
        docFallbacks.clear();
        activePageKey = null;
      },

      stats() {
        return {
          pages: pages.size,
          slots: slots.size,
          pending: pendingQueue.size,
        };
      },
    };
  }

  // ---------------------------------------------------------------------------
  // 9. L2: FIT STRIP (MONOTONIC WHOLE-DOCUMENT OVERVIEW & TOOLTIP RENDERER)
  // Renders 100% of DisplayList lines [1 .. totalLines] monotonically with
  // physical-pixel LodPolicy cross-fades, font-batched DrawBatch, zero blank
  // bands, and SurfaceBudget ("fit" pool) bitmap caching.
  // ---------------------------------------------------------------------------
  function hash01(seed) {
    let x = Math.imul(seed ^ 0x9e3779b9, 0x85ebca6b);
    x = Math.imul(x ^ (x >>> 13), 0xc2b2ae35);
    return ((x ^ (x >>> 16)) >>> 0) / 4294967295;
  }

  function heatColor(deg, T) {
    if (deg >= 25) return "#dc2626";
    if (deg >= 12) return "#ea580c";
    if (deg >= 5) return "#d97706";
    if (deg >= 1) return "#2563eb";
    return T.isDark ? "#334155" : "#cbd5e1";
  }

  function shortTitle(name) {
    return String(name || "").replace(/\.(rs|lean|py|ts|tsx|js|jsx|md|json|jsonl|toml|yaml|yml|txt|sh)$/i, "");
  }

  function drawFitStripDocument(ctx, dl, T, lod, opts) {
    const cssW = opts.cssW;
    const cssH = opts.cssH;
    const isMinimap = !!opts.isMinimap;
    const accent = opts.accentColor || T.accent;
    const px = 4;
    const py = 4;
    const pw = cssW - 8;
    const ph = cssH - 8;
    const fold = isMinimap ? 10 : 13;

    // Folded archival page frame
    ctx.save();
    ctx.shadowColor = T.isDark ? "rgba(0,0,0,0.45)" : "rgba(0,0,0,0.12)";
    ctx.shadowBlur = 5;
    ctx.shadowOffsetY = 2;
    drawFoldedPage(ctx, px, py, pw, ph, fold);
    ctx.fillStyle = T.surface;
    ctx.fill();
    ctx.restore();

    drawFoldedPage(ctx, px, py, pw, ph, fold);
    ctx.fillStyle = hexAlpha(T.ftMdBg, 0.42);
    ctx.fill();
    ctx.strokeStyle = T.ftMdBorder;
    ctx.lineWidth = 1;
    ctx.stroke();

    ctx.fillStyle = accent;
    ctx.fillRect(px + 1, py + 1, 22, 3);

    ctx.beginPath();
    ctx.moveTo(px + pw - fold, py);
    ctx.lineTo(px + pw - fold, py + fold);
    ctx.lineTo(px + pw, py + fold);
    ctx.closePath();
    ctx.fillStyle = T.ftMdBorder;
    ctx.fill();
    ctx.strokeStyle = T.borderStrong;
    ctx.lineWidth = 0.75;
    ctx.stroke();

    const ix = px + 6;
    const iw = pw - 12;
    const batch = createDrawBatch();

    batch.push(
      `700 6.2px ${T.fontMono}`,
      T.textMuted,
      1,
      "top",
      "left",
      sharedMetrics.clipMicro(shortTitle(dl.meta.name).toUpperCase(), iw - fold, 6.2, "mono"),
      ix,
      py + 5.5
    );

    ctx.strokeStyle = T.isDark ? "rgba(148,163,184,0.18)" : "rgba(15,23,42,0.10)";
    ctx.lineWidth = 0.6;
    ctx.beginPath();
    ctx.moveTo(ix, py + 15);
    ctx.lineTo(px + pw - 6, py + 15);
    ctx.stroke();

    const bodyY0 = py + 18;
    const bodyY1 = py + ph - 15;
    const bodyH = Math.max(24, bodyY1 - bodyY0);
    const totalLines = Math.max(1, dl.totalLines);
    const blocks = dl.blocks;

    // Partition [bodyY0 .. bodyY1] into monotonic vertical Bands mapped 1:1 to source lines
    const pitch = Math.max(lod.minLinePitchPx, bodyH / Math.max(1, Math.min(totalLines, Math.floor(bodyH / lod.minLinePitchPx))));
    const nBands = Math.max(1, Math.min(totalLines, Math.floor(bodyH / pitch)));
    const bandH = bodyH / nBands;
    const bodyPx = Math.max(2.1, Math.min(4.8, bandH * 0.86));
    const h1Px = Math.max(bodyPx + 2.2, Math.min(8.4, bodyPx * 2.0));
    const h2Px = Math.max(bodyPx + 1.2, Math.min(6.6, bodyPx * 1.55));
    const h3Px = Math.max(bodyPx + 0.6, Math.min(5.5, bodyPx * 1.25));

    const rTitle = lod.resolve("title", h1Px, 1);
    const rHead2 = lod.resolve("heading", h2Px, 1);
    const rHead3 = lod.resolve("heading", h3Px, 1);
    const rFm = lod.resolve("frontmatter", Math.min(3.8, bodyPx * 0.92), 1);
    const rTable = lod.resolve("table", Math.min(4.0, bodyPx * 0.92), 1);
    const rDiag = lod.resolve("diagram", Math.min(4.8, bodyPx + 0.6), 1);
    const rProse = lod.resolve("prose", bodyPx, 1);
    const rCode = lod.resolve("code", Math.min(3.9, bodyPx * 0.92), 1);

    ctx.save();
    ctx.beginPath();
    ctx.rect(ix - 1, bodyY0, iw + 2, bodyH);
    ctx.clip();

    // Advance block cursor linearly (O(nBands + blocks.length) total!)
    let bPtr = 0;
    let skipUntilY = bodyY0;

    for (let b = 0; b < nBands; b++) {
      const y = bodyY0 + b * bandH;
      if (y < skipUntilY - 0.5) continue;

      const l0 = 1 + Math.floor((b / nBands) * totalLines);
      const l1 = Math.max(l0, Math.min(totalLines, Math.floor(((b + 1) / nBands) * totalLines)));

      while (bPtr < blocks.length && blocks[bPtr].l1 < l0) bPtr++;

      // Pick highest-weight non-spacer block overlapping [l0 .. l1]
      let pick = null;
      let pickPri = -1;
      for (let bi = bPtr; bi < blocks.length && blocks[bi].l0 <= l1; bi++) {
        const blk = blocks[bi];
        if (blk.kind === "spacer" || blk.kind === "hr") continue;
        if (blk.weight > pickPri) {
          pick = blk;
          pickPri = blk.weight;
        }
      }
      if (!pick) continue;

      // Choose the exact intra-block line corresponding to band midpoint for zero repetition
      const midLn = Math.floor((l0 + l1) * 0.5);
      const relIdx = Math.max(0, midLn - pick.l0);

      if (pick.kind === "h1") {
        const bh = Math.min(bodyY1 - y, Math.max(bandH, h1Px + 3.4));
        ctx.fillStyle = hexAlpha(accent, T.isDark ? 0.22 : 0.11);
        ctx.fillRect(ix, y, iw, bh);
        ctx.fillStyle = accent;
        ctx.fillRect(ix, y, 2.2, bh);
        if (rTitle.sketchAlpha > 0.02) {
          ctx.fillStyle = T.inkStrong;
          ctx.globalAlpha = rTitle.sketchAlpha;
          ctx.fillRect(ix + 4, y + bh * 0.3, iw * 0.72, Math.max(2, bh * 0.4));
          ctx.globalAlpha = 1;
        }
        if (rTitle.textAlpha > 0.02 && pick.text) {
          batch.push(
            `700 ${h1Px.toFixed(1)}px ${T.fontSerif}`,
            T.inkStrong,
            rTitle.textAlpha,
            "middle",
            "left",
            sharedMetrics.clipMicro(pick.text, iw - 5, h1Px, "serif"),
            ix + 4,
            y + bh / 2
          );
        }
        skipUntilY = y + bh + 1.2;
      } else if (pick.kind === "h2") {
        const bh = Math.min(bodyY1 - y, Math.max(bandH, h2Px + 2.4));
        if (rHead2.sketchAlpha > 0.02) {
          ctx.fillStyle = T.inkStrong;
          ctx.globalAlpha = rHead2.sketchAlpha;
          ctx.fillRect(ix, y + 0.8, iw * 0.62, Math.max(1.6, bh * 0.45));
          ctx.globalAlpha = 1;
        }
        if (rHead2.textAlpha > 0.02 && pick.text) {
          batch.push(
            `700 ${h2Px.toFixed(1)}px ${T.fontSerif}`,
            T.inkStrong,
            rHead2.textAlpha,
            "top",
            "left",
            sharedMetrics.clipMicro(pick.text, iw, h2Px, "serif"),
            ix,
            y + 0.4
          );
        }
        ctx.fillStyle = T.isDark ? "rgba(148,163,184,0.20)" : "rgba(15,23,42,0.12)";
        ctx.fillRect(ix, y + bh - 0.8, iw, 0.6);
        skipUntilY = y + bh + 0.8;
      } else if (pick.kind === "h3" || pick.kind === "h4") {
        const bh = Math.min(bodyY1 - y, Math.max(bandH, h3Px + 1.6));
        if (rHead3.sketchAlpha > 0.02) {
          ctx.fillStyle = T.inkMid;
          ctx.globalAlpha = rHead3.sketchAlpha;
          ctx.fillRect(ix + 1.5, y + 0.8, iw * 0.48, Math.max(1.3, bh * 0.4));
          ctx.globalAlpha = 1;
        }
        if (rHead3.textAlpha > 0.02 && pick.text) {
          batch.push(
            `700 ${h3Px.toFixed(1)}px ${T.fontSans}`,
            T.inkMid,
            rHead3.textAlpha,
            "top",
            "left",
            sharedMetrics.clipMicro(pick.text, iw - 2, h3Px, "sans"),
            ix + 1.5,
            y + 0.3
          );
        }
        skipUntilY = y + bh + 0.5;
      } else if (pick.kind === "diagram") {
        const bh = Math.min(bodyY1 - y, Math.max(5.0, Math.min(18, bandH * 3)));
        ctx.fillStyle = T.isDark ? "rgba(104,181,248,0.10)" : "rgba(20,116,184,0.07)";
        ctx.fillRect(ix, y, iw, bh);
        ctx.strokeStyle = hexAlpha(accent, 0.45);
        ctx.lineWidth = 0.6;
        ctx.strokeRect(ix + 0.3, y + 0.3, iw - 0.6, bh - 0.6);
        if (bh >= 8 && rDiag.textAlpha > 0.02 && pick.text) {
          const dPx = Math.min(4.8, bodyPx + 0.6);
          batch.push(
            `600 ${dPx.toFixed(1)}px ${T.fontSans}`,
            T.inkMid,
            rDiag.textAlpha,
            "middle",
            "left",
            sharedMetrics.clipMicro(`▣ ${pick.text}`, iw - 4, dPx, "sans"),
            ix + 2.5,
            y + bh / 2
          );
        }
        skipUntilY = y + bh + 1;
      } else if (pick.kind === "table") {
        const rh = Math.max(bandH, 2.4);
        ctx.fillStyle = b % 2 === 0
          ? (T.isDark ? "rgba(148,163,184,0.09)" : "rgba(15,23,42,0.045)")
          : (T.isDark ? "rgba(148,163,184,0.03)" : "rgba(15,23,42,0.015)");
        ctx.fillRect(ix, y, iw, rh);
        ctx.strokeStyle = T.isDark ? "rgba(148,163,184,0.28)" : "rgba(15,23,42,0.18)";
        ctx.lineWidth = 0.45;
        ctx.strokeRect(ix, y, iw, rh);
        const rows = pick.rows || [];
        const rowCells = rows.length > 0 ? rows[Math.min(rows.length - 1, relIdx)] : [];
        const nCols = Math.max(2, Math.min(4, pick.cols || (rowCells && rowCells.length) || 3));
        for (let c = 1; c < nCols; c++) {
          const cx = ix + (iw * c) / nCols;
          ctx.beginPath();
          ctx.moveTo(cx, y);
          ctx.lineTo(cx, y + rh);
          ctx.stroke();
        }
        if (rTable.textAlpha > 0.02 && rowCells && rowCells.length > 0) {
          const tPx = Math.max(2.1, Math.min(4.0, bodyPx * 0.92));
          const colW = iw / nCols;
          const font = `500 ${tPx.toFixed(1)}px ${T.fontSans}`;
          for (let c = 0; c < Math.min(nCols, rowCells.length); c++) {
            if (!rowCells[c]) continue;
            batch.push(
              font,
              T.inkMid,
              rTable.textAlpha,
              "middle",
              "left",
              sharedMetrics.clipMicro(rowCells[c], colW - 2.5, tPx, "sans"),
              ix + c * colW + 1.5,
              y + rh / 2
            );
          }
        }
      } else if (pick.kind === "fm") {
        ctx.fillStyle = T.isDark ? "rgba(148,163,184,0.10)" : "rgba(15,23,42,0.05)";
        ctx.fillRect(ix, y, iw, Math.max(bandH, 2.2));
        const fmLine = (pick.lines && pick.lines[Math.min(pick.lines.length - 1, relIdx)]) || pick.text;
        if (rFm.textAlpha > 0.02 && fmLine) {
          const mPx = Math.max(2.1, Math.min(3.8, bodyPx * 0.92));
          batch.push(
            `600 ${mPx.toFixed(1)}px ${T.fontMono}`,
            T.textMuted,
            rFm.textAlpha,
            "middle",
            "left",
            sharedMetrics.clipMicro(fmLine, iw - 3, mPx, "mono"),
            ix + 2,
            y + bandH / 2
          );
        }
      } else if (pick.kind === "code_fence") {
        ctx.fillStyle = T.codeBg;
        ctx.fillRect(ix, y, iw, Math.max(bandH, 2.2));
        ctx.fillStyle = hexAlpha(accent, 0.35);
        ctx.fillRect(ix, y, 1.2, Math.max(bandH, 2.2));
        const cEntry = pick.lines && pick.lines.length > 0 ? pick.lines[Math.min(pick.lines.length - 1, Math.max(0, relIdx - 1))] : null;
        if (cEntry && cEntry[3]) {
          const ind = Math.min(18, cEntry[0] * 1.4);
          if (rCode.sketchAlpha > 0.02) {
            ctx.fillStyle = T.textMuted;
            ctx.globalAlpha = 0.36 * rCode.sketchAlpha;
            ctx.fillRect(ix + 2.5 + ind, y + bandH * 0.3, Math.min(iw - ind - 4, Math.max(6, cEntry[3].length * 1.3)), Math.max(1, bandH * 0.4));
            ctx.globalAlpha = 1;
          }
          if (rCode.textAlpha > 0.02) {
            const cPx = Math.max(2.0, Math.min(3.9, bodyPx * 0.92));
            batch.push(
              `500 ${cPx.toFixed(1)}px ${T.fontMono}`,
              T.tintColors[cEntry[1]] || T.inkMid,
              rCode.textAlpha,
              "middle",
              "left",
              sharedMetrics.clipMicro(cEntry[3], iw - ind - 3, cPx, "mono"),
              ix + 2.5 + ind,
              y + bandH / 2
            );
          }
        }
      } else {
        // para / list / quote -> proportional sketch + smooth Retina micro-text crossfade!
        const isList = pick.kind === "list";
        const isQuote = pick.kind === "quote";
        const xOff = isList ? 4.5 : isQuote ? 4.0 : 0;
        if (isList) {
          ctx.fillStyle = accent;
          ctx.fillRect(ix + 1.2, y + bandH * 0.35, 1.5, 1.5);
        } else if (isQuote) {
          ctx.fillStyle = T.borderStrong;
          ctx.fillRect(ix, y, 1.5, Math.max(bandH, 2.2));
        }
        const txt = (pick.lines && pick.lines.length > 0 ? pick.lines[Math.min(pick.lines.length - 1, relIdx)] : pick.text) || "";
        if (rProse.sketchAlpha > 0.02 || !txt) {
          const frac = txt ? Math.min(0.96, Math.max(0.28, txt.length / 72)) : 0.62 + hash01(b * 19 + l0) * 0.32;
          ctx.fillStyle = T.inkSketch;
          ctx.globalAlpha = txt ? rProse.sketchAlpha : 0.85;
          ctx.fillRect(ix + xOff, y + bandH * 0.3, (iw - xOff) * frac, Math.max(1.1, bandH * 0.42));
          ctx.globalAlpha = 1;
        }
        if (rProse.textAlpha > 0.02 && txt) {
          batch.push(
            `400 ${bodyPx.toFixed(1)}px ${T.fontSerif}`,
            T.inkBody,
            rProse.textAlpha,
            "middle",
            "left",
            sharedMetrics.clipMicro(txt, iw - xOff, bodyPx, "serif"),
            ix + xOff,
            y + bandH / 2
          );
        }
      }
    }

    batch.flush(ctx);
    ctx.restore();

    // Footer metadata line
    ctx.strokeStyle = T.isDark ? "rgba(148,163,184,0.18)" : "rgba(15,23,42,0.10)";
    ctx.lineWidth = 0.6;
    ctx.beginPath();
    ctx.moveTo(ix, py + ph - 13);
    ctx.lineTo(px + pw - 6, py + ph - 13);
    ctx.stroke();

    ctx.fillStyle = T.textMuted;
    ctx.font = `600 6.2px ${T.fontMono}`;
    ctx.textAlign = "left";
    ctx.textBaseline = "bottom";
    ctx.fillText((dl.ft || "DOC").toUpperCase(), ix, py + ph - 3);
    ctx.textAlign = "right";
    ctx.fillText(`${formatCompact(totalLines)}L · ${formatCompact(dl.meta.byteLen || 0)}B`, px + pw - 6, py + ph - 3);

    return { contentTop: bodyY0, contentBottom: bodyY1, totalLines };
  }

  function drawFitStripCodeOrData(ctx, dl, T, lod, opts) {
    const cssW = opts.cssW;
    const cssH = opts.cssH;
    const accent = opts.accentColor || T.accent;
    const hasAlert = !!(opts.isSorry || dl.meta.stats.alerts > 0);
    const hasCycle = !!opts.isCycle;
    const gCol = hasAlert ? T.statusError : accent;

    const px = 4;
    const py = 4;
    const pw = cssW - 8;
    const ph = cssH - 8;
    const bgCol = T.isDark ? "#1b1e27" : "#ffffff";
    const gutterBg = T.isDark ? "#15171e" : "#f9fafb";

    ctx.save();
    ctx.shadowColor = T.isDark ? "rgba(0,0,0,0.55)" : "rgba(15,23,42,0.14)";
    ctx.shadowBlur = 6;
    ctx.shadowOffsetY = 2;
    ctx.fillStyle = bgCol;
    ctx.fillRect(px, py, pw, ph);
    ctx.restore();

    ctx.save();
    ctx.beginPath();
    ctx.rect(px, py, pw, ph);
    ctx.clip();

    const headH = 18;
    ctx.fillStyle = hexAlpha(gCol, T.isDark ? 0.28 : 0.14);
    ctx.fillRect(px, py, pw, headH);
    ctx.fillStyle = gCol;
    ctx.fillRect(px, py, pw, 2.5);

    const ftTag = String(opts.ftTag || dl.ft || "FILE").toUpperCase().slice(0, 6);
    ctx.fillStyle = T.text;
    ctx.font = `800 7px ${T.fontMono}`;
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    ctx.fillText(ftTag, px + 5, py + 10.5);

    ctx.textAlign = "right";
    if (hasAlert) {
      ctx.fillStyle = T.statusError;
      ctx.fillText("★ SORRY", px + pw - 5, py + 10.5);
    } else if (hasCycle) {
      ctx.fillStyle = T.statusError;
      ctx.fillText("↻ CYCLE", px + pw - 5, py + 10.5);
    } else {
      ctx.fillStyle = T.textMuted;
      ctx.font = `600 6.5px ${T.fontMono}`;
      const symCnt = opts.symCount != null ? opts.symCount : dl.meta.stats.symbols;
      ctx.fillText(`${symCnt} sym`, px + pw - 5, py + 10.5);
    }

    const footerH = 14;
    const trackY0 = py + headH + 2;
    const trackY1 = py + ph - footerH - 2;
    const trackH = Math.max(20, trackY1 - trackY0);
    const totalLines = Math.max(1, dl.totalLines);

    const gutterW = 13;
    ctx.fillStyle = gutterBg;
    ctx.fillRect(px, py + headH, gutterW, trackH + 4);
    ctx.fillStyle = heatColor(opts.couplingDeg || 0, T);
    ctx.fillRect(px, py + headH, 2.5, trackH + 4);
    ctx.strokeStyle = T.border;
    ctx.lineWidth = 0.6;
    ctx.beginPath();
    ctx.moveTo(px + gutterW, py + headH);
    ctx.lineTo(px + gutterW, trackY1 + 2);
    ctx.stroke();

    ctx.fillStyle = T.textMuted;
    ctx.font = `600 5.5px ${T.fontMono}`;
    ctx.textAlign = "right";
    ctx.textBaseline = "top";
    ctx.fillText("1", px + gutterW - 1.5, trackY0 + 1);
    ctx.textBaseline = "bottom";
    ctx.fillText(formatCompact(totalLines), px + gutterW - 1.5, trackY1 - 1);

    const codeX = px + gutterW + 2.5;
    const fullCodeW = pw - gutterW - 5.5;
    const batch = createDrawBatch();

    if (dl.complete) {
      const pitch = Math.max(lod.minLinePitchPx, trackH / Math.max(1, Math.min(totalLines, Math.floor(trackH / lod.minLinePitchPx))));
      const nBands = Math.max(1, Math.min(totalLines, Math.floor(trackH / pitch)));
      const bandH = trackH / nBands;
      const codePx = Math.max(2.0, Math.min(4.2, bandH * 0.86));
      const rCode = lod.resolve("code", codePx, 1);
      const rLand = lod.resolve("codeLandmark", codePx, 1);
      const blocks = dl.blocks;
      let bPtr = 0;

      ctx.save();
      ctx.beginPath();
      ctx.rect(codeX, trackY0, fullCodeW, trackH);
      ctx.clip();

      const font = `500 ${codePx.toFixed(1)}px ${T.fontMono}`;
      for (let b = 0; b < nBands; b++) {
        const l0 = 1 + Math.floor((b / nBands) * totalLines);
        const l1 = Math.max(l0, Math.min(totalLines, Math.floor(((b + 1) / nBands) * totalLines)));
        while (bPtr < blocks.length && blocks[bPtr].l1 < l0) bPtr++;

        let best = null;
        let bestPri = -1;
        for (let bi = bPtr; bi < blocks.length && blocks[bi].l0 <= l1; bi++) {
          const blk = blocks[bi];
          const lines = blk.lines || [];
          const startOff = Math.max(0, l0 - blk.l0);
          const endOff = Math.min(lines.length - 1, l1 - blk.l0);
          for (let oi = startOff; oi <= endOff; oi++) {
            const entry = lines[oi];
            if (!entry || !entry[3]) continue;
            const pri = entry[2] ? 3 : entry[1] === TINT.COMMENT ? 1 : 2;
            if (pri > bestPri) {
              best = entry;
              bestPri = pri;
              if (pri === 3) break;
            }
          }
          if (bestPri === 3) break;
        }
        if (!best) continue;

        const y = trackY0 + b * bandH + bandH / 2;
        const ind = Math.min(20, best[0] * 1.35);
        const tint = T.tintColors[best[1]] || T.textMeta;
        const res = best[2] ? rLand : rCode;

        if (res.sketchAlpha > 0.02) {
          ctx.fillStyle = tint;
          ctx.globalAlpha = (best[2] ? 0.72 : 0.34) * res.sketchAlpha;
          const lw = Math.min(fullCodeW - ind - 2, Math.max(5, best[3].length * 1.4));
          ctx.fillRect(codeX + ind, y - bandH * 0.3, lw, Math.max(1.1, bandH * 0.55));
          ctx.globalAlpha = 1;
        }
        if (res.textAlpha > 0.02) {
          const alpha = (best[2] ? 0.94 : best[1] === TINT.COMMENT ? 0.56 : 0.80) * res.textAlpha;
          batch.push(
            font,
            tint,
            alpha,
            "middle",
            "left",
            sharedMetrics.clipMicro(best[3], fullCodeW - ind - 2, codePx, "mono"),
            codeX + ind,
            y
          );
        }
      }
      batch.flush(ctx);
      ctx.restore();
    } else {
      // Coarse fallback stripes
      const nBg = Math.max(12, Math.floor(trackH / 3.4));
      ctx.fillStyle = T.isDark ? "rgba(148,163,184,0.12)" : "rgba(15,23,42,0.085)";
      for (let li = 0; li < nBg; li++) {
        const ly = trackY0 + (li / nBg) * trackH;
        const ind = (li % 3) * 3;
        const lw = Math.max(6, (fullCodeW * 0.55 - ind) * (0.35 + hash01(li * 13 + totalLines) * 0.6));
        ctx.fillRect(codeX + ind, ly, lw, 1.3);
      }
    }

    // Optional symbol spine ticks & anti-overlapped right-margin landmarks
    const syms = opts.syms;
    const kindColors = opts.kindColors;
    const isDag = !!opts.isDag;
    if (Array.isArray(syms) && syms.length > 0) {
      const maxL = Math.max(totalLines, syms[syms.length - 1][2] || 1, 1);
      const codeW = Math.min(54, Math.max(36, Math.round(pw * 0.42)));
      const annoX = codeX + codeW + 3.5;
      const annoW = px + pw - annoX - 2.5;

      for (let si = 0; si < syms.length; si++) {
        const [code, sl0, sl1] = syms[si];
        const sy = trackY0 + ((sl0 - 1) / maxL) * trackH;
        const sh = Math.max(2.0, ((Math.max(1, sl1 - sl0 + 1)) / maxL) * trackH);
        const isPrimary = code === 0 || (isDag && (code === 3 || code === 4 || code === 5));
        ctx.fillStyle = (kindColors && kindColors[code]) || gCol;
        if (dl.complete) {
          ctx.globalAlpha = code === 4 && isDag ? 0.95 : isPrimary ? 0.78 : 0.42;
          ctx.fillRect(codeX - 2, sy, isPrimary ? 2.6 : 1.5, Math.min(sh, trackY1 - sy));
        } else {
          const ind = isPrimary ? 0 : code === 1 ? 2.5 : 5;
          ctx.globalAlpha = code === 4 && isDag ? 1 : isPrimary ? 0.92 : 0.76;
          ctx.fillRect(codeX + ind, sy, Math.max(4, codeW - ind), Math.min(sh, trackY1 - sy));
        }
      }
      ctx.globalAlpha = 1;

      const scored = syms.map((s) => {
        const [code, sl0, sl1, name] = s;
        let pri = Math.max(1, sl1 - sl0 + 1) * 0.15;
        if (isDag) {
          pri += code === 4 ? 500 : code === 5 ? 240 : code === 3 ? 160 : code === 0 ? 110 : 40;
        } else {
          pri += code === 0 ? 160 : code === 4 ? 90 : code === 1 ? 70 : 45;
        }
        return { code, name, pri, rawY: trackY0 + ((sl0 - 1) / maxL) * trackH };
      });
      scored.sort((a, b) => b.pri - a.pri);

      const maxLandmarks = Math.min(10, Math.max(4, Math.floor(trackH / 20)));
      const picked = [];
      for (const cand of scored) {
        if (picked.length >= maxLandmarks) break;
        if (!cand.name) continue;
        if (!(isDag && cand.code === 4) && picked.some((p) => Math.abs(p.rawY - cand.rawY) < trackH / (maxLandmarks * 2.1))) {
          continue;
        }
        picked.push(cand);
      }
      picked.sort((a, b) => a.rawY - b.rawY);

      const minGap = 11.5;
      const ly = picked.map((p) => Math.max(trackY0 + 5, Math.min(trackY1 - 5, p.rawY)));
      for (let pass = 0; pass < 6; pass++) {
        for (let i = 1; i < ly.length; i++) {
          if (ly[i] - ly[i - 1] < minGap) {
            const mid = (ly[i] + ly[i - 1]) / 2;
            ly[i - 1] = mid - minGap / 2;
            ly[i] = mid + minGap / 2;
          }
        }
        for (let i = 0; i < ly.length; i++) {
          ly[i] = Math.max(trackY0 + 5, Math.min(trackY1 - 5, ly[i]));
        }
      }

      const annoBatch = createDrawBatch();
      for (let i = 0; i < picked.length; i++) {
        const p = picked[i];
        const col = (kindColors && kindColors[p.code]) || gCol;
        const yLab = ly[i];
        if (dl.complete) {
          ctx.fillStyle = T.isDark ? "rgba(27,30,39,0.86)" : "rgba(255,255,255,0.88)";
          ctx.fillRect(annoX - 1, yLab - 4.8, annoW + 1, 9.6);
        } else {
          ctx.strokeStyle = hexAlpha(col, T.isDark ? 0.72 : 0.62);
          ctx.lineWidth = 0.75;
          ctx.beginPath();
          ctx.moveTo(codeX + codeW + 0.5, p.rawY);
          ctx.lineTo(annoX - 2, yLab);
          ctx.lineTo(annoX, yLab);
          ctx.stroke();
        }
        ctx.fillStyle = col;
        ctx.beginPath();
        ctx.arc(annoX + 1.5, yLab, 1.7, 0, Math.PI * 2);
        ctx.fill();
        annoBatch.push(
          `${isDag && p.code === 4 ? "700" : "600"} 6.2px ${T.fontMono}`,
          isDag && p.code === 4 ? T.statusError : T.text,
          1,
          "middle",
          "left",
          sharedMetrics.clipMicro(p.name, annoW - 4, 6.2, "mono"),
          annoX + 4.5,
          yLab
        );
      }
      annoBatch.flush(ctx);
    }

    // Footer with symbol-kind composition bar
    const fy = py + ph - footerH;
    ctx.fillStyle = gutterBg;
    ctx.fillRect(px, fy, pw, footerH);
    const kc = opts.kindCounts;
    const kSum = Array.isArray(kc) ? kc.reduce((a, b) => a + b, 0) : 0;
    if (kSum > 0) {
      let kx = px + 4;
      const kw = pw - 8;
      for (let k = 0; k < kc.length; k++) {
        if (!kc[k]) continue;
        const sw = (kc[k] / kSum) * kw;
        ctx.fillStyle = (kindColors && kindColors[k]) || gCol;
        ctx.fillRect(kx, fy + 2.5, Math.max(1, sw), 3.2);
        kx += sw;
      }
    }
    ctx.fillStyle = T.textMuted;
    ctx.font = `600 6px ${T.fontMono}`;
    ctx.textAlign = "left";
    ctx.textBaseline = "bottom";
    ctx.fillText(opts.footerLeft || `${formatCompact(totalLines)}L`, px + 4, py + ph - 1.5);
    ctx.textAlign = "right";
    ctx.fillText(opts.footerRight || `${formatCompact(dl.meta.byteLen || 0)}B`, px + pw - 4, py + ph - 1.5);
    ctx.restore();

    ctx.strokeStyle = hasAlert ? T.statusError : T.borderStrong;
    ctx.lineWidth = hasAlert ? 1.4 : 1;
    ctx.strokeRect(px + 0.5, py + 0.5, pw - 1, ph - 1);

    return { contentTop: trackY0, contentBottom: trackY1, totalLines };
  }

  function renderFitStrip(canvas, displayList, theme, lodPolicy, opts) {
    if (!canvas || !displayList) return null;
    const o = opts || {};
    const T = resolveTheme(theme);
    const dpr = resolveDevicePixelRatio(o.dpr || (lodPolicy && lodPolicy.dpr));
    const lod = lodPolicy || createLodPolicy(o.lod || "retina", dpr);
    const cssW = Math.max(60, Math.round(o.width || 148));
    const cssH = Math.max(120, Math.round(o.height || 260));
    const tw = Math.round(cssW * dpr);
    const th = Math.round(cssH * dpr);

    if (canvas.style) {
      canvas.style.width = `${cssW}px`;
      canvas.style.height = `${cssH}px`;
    }
    if (canvas.width !== tw || canvas.height !== th) {
      canvas.width = tw;
      canvas.height = th;
    }

    const ctx = canvas.getContext("2d");
    if (!ctx) return null;

    const registry = o.registry || null;
    const budget = (registry && registry.budget) || o.budget || null;
    const telemetry = (registry && registry.telemetry) || null;
    const accentKey = o.accentColor || T.accent;
    const cacheKey = `${displayList.docId}|${displayList.complete ? 1 : 0}|${cssW}x${cssH}@${dpr}|${lod.hash()}|${T.themeKey}|${accentKey}|${o.isMinimap ? 1 : 0}`;
    const geomMap = registry && registry._fitGeoms;

    const t0 = typeof performance !== "undefined" && performance.now ? performance.now() : Date.now();
    if (budget && geomMap) {
      const cachedSurface = budget.get("fit", cacheKey);
      const cachedGeom = geomMap.get(cacheKey);
      if (cachedSurface && cachedGeom) {
        ctx.setTransform(1, 0, 0, 1, 0, 0);
        ctx.clearRect(0, 0, tw, th);
        ctx.drawImage(cachedSurface, 0, 0);
        if (telemetry) telemetry.fitHits++;
        return {
          ...cachedGeom,
          rasterMs: (typeof performance !== "undefined" && performance.now ? performance.now() : Date.now()) - t0,
          cacheHit: true,
        };
      }
    }

    const off = budget ? createSurfaceCanvas(tw, th, o.surfaceFactory) : null;
    const targetCtx = off ? off.getContext("2d") : ctx;
    targetCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
    targetCtx.clearRect(0, 0, cssW, cssH);

    const drawOpts = { ...o, cssW, cssH };
    const geom =
      displayList.kind === "doc"
        ? drawFitStripDocument(targetCtx, displayList, T, lod, drawOpts)
        : drawFitStripCodeOrData(targetCtx, displayList, T, lod, drawOpts);

    if (off) {
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, tw, th);
      ctx.drawImage(off, 0, 0);
      if (budget && geomMap) {
        budget.put("fit", cacheKey, off, tw * th * 4, () => geomMap.delete(cacheKey));
        geomMap.set(cacheKey, geom);
      }
    }

    const rasterMs = (typeof performance !== "undefined" && performance.now ? performance.now() : Date.now()) - t0;
    if (telemetry) {
      telemetry.fitMisses++;
      telemetry.fitRasterMs = rasterMs;
    }
    return { ...geom, rasterMs, cacheHit: false };
  }

  // ---------------------------------------------------------------------------
  // 10. VIZDOC REGISTRY (SHARED CACHE, BUDGET, ATLAS & TELEMETRY COORDINATOR)
  // ---------------------------------------------------------------------------
  function createRegistry(opts) {
    const budget = createSurfaceBudget(opts && opts.budgetLimits);
    const maxDisplayLists = (opts && opts.maxDisplayLists) || MAX_DISPLAY_LISTS;
    const displayLists = new Map();
    const fitGeoms = new Map();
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
    const atlas = createCardAtlas(budget, telemetry, opts && opts.atlasOpts);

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
      atlas,
      _fitGeoms: fitGeoms,
      getDisplayList,

      getAtlas() {
        return atlas;
      },

      getTelemetry() {
        return {
          ...telemetry,
          displayListCount: displayLists.size,
          atlas: atlas.stats(),
          budget: budget.stats(),
        };
      },

      clear() {
        displayLists.clear();
        fitGeoms.clear();
        atlas.invalidate();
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
    createCardAtlas,
    renderFitStrip,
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

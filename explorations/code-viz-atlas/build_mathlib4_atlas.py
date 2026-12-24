#!/usr/bin/env python3
"""Build the standalone offline Mathlib4 Multi-Granularity & Code River Atlas HTML.

Reuses the shared OKLCH design system (atlas.css), VizDoc (vizdoc.js), standalone
CodeRiver (code_river.js), and the 6 Mathlib4 plates (mathlib4_views_a.js,
mathlib4_views_b.js, mathlib4_app.js). Writes atomically via scripts/atomic_write.py.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[1]
SCRIPTS_DIR = REPO_ROOT / "scripts"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

from atomic_write import write_text_atomic  # noqa: E402
import build_atlas  # noqa: E402
import extract_mathlib4  # noqa: E402


def build_font_css(fonts_dir: Path | None) -> tuple[str, str]:
    resolved = build_atlas.discover_fonts_dir(fonts_dir)
    if resolved is None:
        return "", "system font stack"
    css = build_atlas.build_embedded_font_css(resolved)
    if not css:
        return "", "system font stack"
    return css, f"embedded fonts from {resolved.name}/"


def escape_json_script(raw_json: str) -> str:
    return (
        raw_json.replace("<", "\\u003c")
        .replace(">", "\\u003e")
        .replace("&", "\\u0026")
        .replace("\u2028", "\\u2028")
        .replace("\u2029", "\\u2029")
    )


MATHLIB_EXTRA_CSS = """
/* Mathlib4 Atlas focused layout extensions on top of shared atlas.css */
.hero-top {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  gap: 16px;
}
.hero-sub {
  margin: 4px 0 10px;
  font-size: 13px;
  color: var(--text-sec);
  font-variant-numeric: tabular-nums;
}
.hero-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}
.dist-swatch {
  display: inline-block;
  width: 8px;
  height: 8px;
  flex-shrink: 0;
}
.plate-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: 18px;
  padding: 16px;
  max-width: 1680px;
  margin: 0 auto;
}
.plate-card {
  background: var(--surface);
  border: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  min-width: 0;
}
.plate-hdr {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  align-items: flex-start;
  gap: 8px 14px;
  padding: 10px 14px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--surface-raised);
}
.plate-titles {
  min-width: 240px;
  flex: 1 1 420px;
}
.plate-titles h2 {
  margin: 0;
  font-family: var(--font-serif);
  font-size: 16px;
  line-height: 1.28;
  color: var(--text);
}
.plate-sub {
  margin: 3px 0 0;
  font-size: 12px;
  color: var(--text-sec);
  line-height: 1.35;
}
.plate-tools {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}
.modal-hdr,
.reader-hdr {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 14px;
  border-bottom: 1px solid var(--border);
  background: var(--surface-raised);
  flex-shrink: 0;
}
.reader-body {
  grid-template-columns: 224px minmax(0, 1fr) 260px;
}
@media (max-width: 960px) {
  .reader-body {
    grid-template-columns: minmax(0, 1fr);
  }
  .ml-reader-rail {
    display: none;
  }
}
.hover-panel {
  max-width: 520px;
}
.hover-body {
  display: flex;
  flex-direction: row;
  gap: 12px;
  align-items: flex-start;
}
.hover-text {
  min-width: 0;
  flex: 1 1 250px;
}
.hover-thumb-col {
  flex: 0 0 150px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  cursor: pointer;
}
.ml-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px 14px;
  padding: 10px 16px;
  border-bottom: 1px solid var(--border);
  background: var(--surface);
}
.ml-time-wrap {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}
.ml-time-label {
  min-width: 148px;
  font-weight: 600;
  color: var(--text);
}
.tool-seg {
  display: inline-flex;
  border: 1px solid var(--border);
}
.tool-seg .tool-btn {
  border: none;
  border-right: 1px solid var(--border);
}
.tool-seg .tool-btn:last-child {
  border-right: none;
}
.tool-btn {
  background: var(--surface);
  color: var(--text-sec);
  border: 1px solid var(--border);
  padding: 3px 8px;
  font-size: 11.5px;
  font-family: var(--font-sans);
  font-weight: 600;
  cursor: pointer;
  transition: background 140ms ease, color 140ms ease, border-color 140ms ease;
}
.tool-btn:hover {
  background: var(--surface-raised);
  color: var(--text);
}
.tool-btn.is-on {
  background: var(--text);
  color: var(--surface);
  border-color: var(--text);
}
.plate-card.is-wide {
  grid-column: 1 / -1;
}
.plate-num {
  display: inline-block;
  font-family: var(--font-mono);
  font-size: 11px;
  font-weight: 700;
  padding: 1px 5px;
  margin-right: 5px;
  background: var(--surface-raised);
  border: 1px solid var(--border);
  color: var(--text-sec);
}
.dist-item {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 7px;
  border: 1px solid var(--border-subtle);
  background: var(--surface);
  color: var(--text-sec);
  font-size: 11.5px;
  font-family: var(--font-sans);
  cursor: pointer;
}
.dist-item.is-active {
  border-color: var(--text);
  color: var(--text);
  font-weight: 700;
}
.ml-reader-rail {
  width: 224px;
  flex-shrink: 0;
  border-right: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  background: var(--surface-raised);
  min-height: 0;
}
.ml-reader-rail-hdr {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 8px;
  border-bottom: 1px solid var(--border-subtle);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}
.ml-reader-rail-body {
  position: relative;
  flex: 1 1 auto;
  min-height: 0;
  overflow: hidden;
  padding: 6px;
}
#reader-ribbon-host {
  position: absolute;
  inset: 0;
}
#reader-ribbon-host .vz-ribbon-scroll {
  position: absolute;
  inset: 0;
  overflow-y: auto;
  overflow-x: hidden;
}
#reader-ribbon-host .vz-ribbon-spacer {
  position: relative;
  width: 100%;
}
#reader-ribbon-host .vz-ribbon-canvas {
  position: sticky;
  top: 0;
  left: 0;
  display: block;
}
.code-reader {
  font-family: var(--font-mono);
  font-size: 12px;
  line-height: 1.5;
  padding: 12px 14px;
}
.code-ln-row {
  display: flex;
  gap: 12px;
  white-space: pre;
}
.code-ln-num {
  width: 44px;
  text-align: right;
  color: var(--text-muted);
  user-select: none;
  flex-shrink: 0;
}
.lean-plain-pre {
  margin: 0;
  padding: 14px 16px;
  font-family: var(--font-mono);
  font-size: 12px;
  line-height: 1.48;
  white-space: pre;
  overflow-x: auto;
}
"""

HTML_TEMPLATE = """<!doctype html>
<html lang="en" data-theme="light">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Mathlib4 Comprehensive Code River &amp; Multi-Granularity Atlas</title>
<style>
__FONTS_CSS__
__BASE_CSS__
__EXTRA_CSS__
</style>
</head>
<body>
<header class="hero">
  <div class="hero-top">
    <div>
      <h1>Mathlib4 Code River &amp; Multi-Granularity Atlas</h1>
      <p id="hero-meta" class="hero-sub">Loading Mathlib4 telemetry…</p>
    </div>
    <div class="hero-actions">
      <button type="button" id="theme-btn" class="tool-btn">☾ Dark Mode</button>
    </div>
  </div>
  <div class="dist-wrap">
    <div id="dist-bar" class="dist-bar" aria-label="Mathematical continent distribution"></div>
    <div id="dist-legend" class="dist-legend"></div>
  </div>
</header>

<div class="ml-bar">
  <div class="ml-time-wrap">
    <button type="button" id="time-play-btn" class="tool-btn">▶ Play History</button>
    <input type="range" id="time-slider" min="2" max="100" value="100" aria-label="Historical month scrubber">
    <span id="time-label" class="ml-time-label">Full History</span>
  </div>
  <span style="font-size:11.5px;color:var(--text-muted)">
    Hover any stream, area, hub, or package for anchored VizDoc .lean previews · Click areas/packages in M2 to drill L0→L1→L2 · Click any hub/module to open the full Lean 4 VizDoc Reader
  </span>
</div>

<main id="plate-grid" class="plate-grid"></main>

<div id="hover-panel" class="hover-panel" role="tooltip" aria-live="polite">
  <div class="hover-body">
    <div class="hover-text">
      <div id="ht-title" class="ht-title"></div>
      <div id="ht-meta" class="ht-meta"></div>
    </div>
    <div id="hover-thumb-col" class="hover-thumb-col" style="display:none" title="Click to open full Lean 4 VizDoc Reader">
      <canvas id="hover-thumb-canvas" class="hover-thumb-canvas"></canvas>
      <div id="hover-thumb-cap" class="hover-thumb-cap">LEAN 4 · CLICK TO READ</div>
    </div>
  </div>
</div>

<div id="modal-bg" class="modal-bg" role="dialog" aria-modal="true">
  <div class="modal-card">
    <div class="modal-hdr">
      <h3 id="modal-title" style="margin:0;font-size:15px"></h3>
      <button type="button" id="modal-close-btn" class="tool-btn">✕ Close</button>
    </div>
    <div id="modal-stage" class="modal-stage"></div>
  </div>
</div>

<div id="reader-bg" class="reader-bg" role="dialog" aria-modal="true">
  <div id="reader-card" class="reader-card">
    <div class="reader-hdr">
      <div style="min-width:0">
        <h3 id="reader-title" class="reader-title"></h3>
        <div id="reader-path" class="reader-path"></div>
      </div>
      <div id="reader-stats" class="reader-stats"></div>
      <button type="button" id="reader-close-btn" class="tool-btn">✕ Close</button>
    </div>
    <div class="reader-body">
      <aside class="ml-reader-rail">
        <div class="ml-reader-rail-hdr">
          <button type="button" id="reader-rail-mode-btn" class="tool-btn">L3 Ribbon</button>
          <input type="range" id="reader-zoom-slider" min="18" max="80" value="42" style="width:76px" aria-label="Ribbon zoom">
          <span id="reader-zoom-val">42%</span>
        </div>
        <div class="ml-reader-rail-body">
          <canvas id="reader-fit-canvas" style="display:none"></canvas>
          <div id="reader-ribbon-host"></div>
        </div>
      </aside>
      <div id="reader-main" class="reader-main"></div>
      <aside id="reader-side" class="reader-side"></aside>
    </div>
  </div>
</div>

<script id="mathlib4-data" type="application/json">__DATA_JSON__</script>
<script id="mathlib4-content-gz" type="application/gzip+base64">__CONTENT_GZ_B64__</script>
<script>
__JS_BUNDLE__
</script>
</body>
</html>
"""


def _guard_inline_asset(tag: str, text: str, label: str) -> str:
    if re.search(rf"</{tag}\b", text, re.IGNORECASE):
        raise ValueError(f"Inline {label} asset must not contain </{tag}> closing sequence")
    return text


def build_mathlib4_atlas(
    *,
    out_path: Path,
    data_json_path: Path | None = None,
    mathlib_repo: Path | None = None,
    fonts_dir: Path | None = None,
    max_embed_files: int = 180,
) -> Path:
    if data_json_path is None:
        if mathlib_repo is None:
            raise ValueError("Provide either --data-json or --mathlib-repo")
        data_json_path = out_path.parent / "mathlib4-data.json"
        extract_mathlib4.extract_mathlib4(mathlib_repo, data_json_path, max_embed_files=max_embed_files)

    raw_data = data_json_path.read_text(encoding="utf-8")
    # Validate JSON parses cleanly before embedding
    json.loads(raw_data)

    arch_path = data_json_path.with_suffix(".content.gz.b64")
    content_gz_b64 = arch_path.read_text(encoding="ascii").strip() if arch_path.is_file() else ""
    if content_gz_b64 and not re.fullmatch(r"[A-Za-z0-9+/=\s]+", content_gz_b64):
        raise ValueError(f"Invalid base64 characters in content archive: {arch_path.name}")
    content_gz_b64 = _guard_inline_asset("script", content_gz_b64, "content archive")

    fonts_css, font_desc = build_font_css(fonts_dir)
    fonts_css = _guard_inline_asset("style", fonts_css, "embedded fonts css")
    base_css = _guard_inline_asset("style", (HERE / "atlas.css").read_text(encoding="utf-8"), "atlas.css")
    extra_css = _guard_inline_asset("style", MATHLIB_EXTRA_CSS, "mathlib extra css")

    js_files = [
        "vizdoc.js",
        "code_river.js",
        "mathlib4_views_a.js",
        "mathlib4_views_b.js",
        "mathlib4_app.js",
    ]
    js_parts = [
        _guard_inline_asset("script", (HERE / fn).read_text(encoding="utf-8"), fn)
        for fn in js_files
    ]
    js_bundle = "\n\n".join(js_parts)

    replacements = {
        "__FONTS_CSS__": fonts_css,
        "__BASE_CSS__": base_css,
        "__EXTRA_CSS__": extra_css,
        "__DATA_JSON__": escape_json_script(raw_data),
        "__CONTENT_GZ_B64__": content_gz_b64,
        "__JS_BUNDLE__": js_bundle,
    }
    token_re = re.compile("|".join(re.escape(k) for k in replacements))
    html = token_re.sub(lambda m: replacements[m.group(0)], HTML_TEMPLATE)

    out_path.parent.mkdir(parents=True, exist_ok=True)
    write_text_atomic(out_path, html)
    print(
        f"Mathlib4 Atlas built: {out_path} ({len(html) / 1024:.1f} KiB raw, "
        f"data {len(raw_data) / 1024:.1f} KiB, gz {len(content_gz_b64) / 1024:.1f} KiB b64, {font_desc})"
    )
    return out_path


def main() -> None:
    parser = argparse.ArgumentParser(description="Build standalone offline Mathlib4 Code River & Multi-Granularity Atlas HTML.")
    parser.add_argument("--data-json", type=Path, default=None, help="Pre-extracted mathlib4-data.json path.")
    parser.add_argument("--mathlib-repo", type=Path, default=None, help="Path to local leanprover-community/mathlib4 checkout.")
    parser.add_argument("--out", type=Path, default=HERE / "dist" / "mathlib4-atlas.html", help="Output standalone HTML path.")
    parser.add_argument("--fonts-dir", type=Path, default=None, help="Optional directory containing Source Sans 3 & PT Serif WOFF2 files.")
    parser.add_argument("--max-embed", type=int, default=180, help="Max flagship .lean source files to embed gzipped.")
    args = parser.parse_args()

    fonts_dir = args.fonts_dir
    if fonts_dir is None and os.environ.get("ATLAS_FONTS_DIR"):
        fonts_dir = Path(os.environ["ATLAS_FONTS_DIR"])

    build_mathlib4_atlas(
        out_path=args.out,
        data_json_path=args.data_json,
        mathlib_repo=args.mathlib_repo,
        fonts_dir=fonts_dir,
        max_embed_files=args.max_embed,
    )


if __name__ == "__main__":
    main()

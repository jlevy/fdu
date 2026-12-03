"""Rewrite scc's per-file Lean counts in the shape of a tokei JSON report.

Usage:
    python3 -I scc_as_tokei.py SCC_JSON OUT_JSON

Reads SCC_JSON, `scc --by-file --format json --include-ext lean
--large-byte-count 1000000000 --large-line-count 1000000000 .` run at the corpus root,
and writes OUT_JSON with scc's Lean files as tokei reports them, `{"Lean": {"reports":
[{"name", "stats": {"code", "comments", "blanks"}}]}}`, so join.py compares scc with fdu
as it compares tokei. Writes nothing else; name an OUT_JSON outside the checkout.
Written for docs/project/research/evidence/lean-sloc-mathlib-2026-12-01.md.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

# The repository root, for the shared atomic writer in scripts/atomic_write.py.
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from scripts.atomic_write import open_atomic


def main() -> None:
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    scc_json, out_json = sys.argv[1:]
    with open(scc_json) as handle:
        languages = json.load(handle)
    reports = [
        {
            "name": entry["Location"],
            "stats": {
                "code": entry["Code"],
                "comments": entry["Comment"],
                "blanks": entry["Blank"],
            },
        }
        for language in languages
        if language["Name"] == "Lean"
        for entry in language.get("Files") or []
    ]
    with open_atomic(out_json, "w") as out:
        json.dump({"Lean": {"reports": reports}}, out)
    print(f"scc Lean files: {len(reports)}")


if __name__ == "__main__":
    main()

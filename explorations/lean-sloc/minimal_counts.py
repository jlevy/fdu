"""Tabulate each tool's Lean line counts for every file in a directory of minimal files.

Usage:
    python3 -I minimal_counts.py FDU_CODE_JSON FDU_COMMENT_JSON FDU_BLANK_JSON \
        LABEL=REPORT_JSON [LABEL=REPORT_JSON ...]

Reads the three fdu list reports join.py reads, run at the directory of minimal files,
and one tokei-shaped report per other tool, run at the same directory: `tokei --types
Lean --output json .`, or scc's report rewritten by scc_as_tokei.py. Prints a Markdown
table with one row per `.lean` file and each tool's (code, comment, blank) for it.
Writes nothing. Written for docs/project/research/evidence/lean-sloc-mathlib-2026-12-01.md.
"""

from __future__ import annotations

import sys
from pathlib import Path

# This directory, for join.py's readers; `-I` leaves the script's directory off the path.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from join import fdu_metric, tokei_rows


def main() -> None:
    if len(sys.argv) < 5 or not all("=" in arg for arg in sys.argv[4:]):
        sys.exit(__doc__)
    code, comment, blank = (fdu_metric(path) for path in sys.argv[1:4])
    tools = {"fdu": {p: (code[p], comment.get(p, 0), blank.get(p, 0)) for p in code}}
    for arg in sys.argv[4:]:
        label, path = arg.split("=", 1)
        tools[label] = tokei_rows(path)
    files = sorted(set().union(*tools.values()))
    print("| File | " + " | ".join(tools) + " |")
    print("| --- |" + " --- |" * len(tools))
    for name in files:
        cells = [str(rows.get(name, "—")).replace(" ", "") for rows in tools.values()]
        print(f"| `{name}` | " + " | ".join(cells) + " |")


if __name__ == "__main__":
    main()

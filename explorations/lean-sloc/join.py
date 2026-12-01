"""Join tokei's and fdu's per-file Lean line counts and list the files where they differ.

Usage:
    python3 -I join.py TOKEI_JSON FDU_CODE_JSON FDU_COMMENT_JSON FDU_BLANK_JSON OUT_TSV

Reads:
    TOKEI_JSON        `tokei --types Lean --output json .`, run at the corpus root.
    FDU_*_JSON        `fdu --cache off --analyze code --view list --sort <metric>
                      --format json --limit all --size apparent .`, run at the same root,
                      once each for code_lines, comment_lines, and code_blank_lines; each
                      list row carries its sort metric as `sort_value`.

Writes OUT_TSV, one row per `.lean` file whose (code, comment, blank) differ, with both
tools' counts, and prints both tools' totals, how many files agree, how many lines apart
the two are, and the sign of fdu minus tokei per file. Writes nothing else; name an
OUT_TSV outside the checkout. Written for
docs/project/research/evidence/lean-sloc-mathlib-2026-12-01.md.
"""

from __future__ import annotations

import json
import sys
from collections import Counter
from pathlib import Path

# The repository root, for the shared atomic writer in scripts/atomic_write.py.
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from scripts.atomic_write import open_atomic

Counts = tuple[int, int, int]


def tokei_rows(path: str) -> dict[str, Counts]:
    """Each Lean file's (code, comments, blanks) from a tokei JSON report."""
    with open(path) as handle:
        data = json.load(handle)
    rows: dict[str, Counts] = {}
    for report in data["Lean"]["reports"]:
        stats = report["stats"]
        rows[report["name"].removeprefix("./")] = (
            stats["code"],
            stats["comments"],
            stats["blanks"],
        )
    return rows


def fdu_metric(path: str) -> dict[str, int]:
    """Each `.lean` file's sorted metric from an fdu JSON list report."""
    with open(path) as handle:
        data = json.load(handle)
    rows: dict[str, int] = {}
    for report in data["reports"]:
        for row in report.get("files") or []:
            if row.get("kind") == "file" and row["path"].endswith(".lean"):
                rows[row["path"]] = row.get("sort_value") or 0
    return rows


def main() -> None:
    if len(sys.argv) != 6:
        sys.exit(__doc__)
    tokei_json, code_json, comment_json, blank_json, out_tsv = sys.argv[1:]
    tokei = tokei_rows(tokei_json)
    code, comment, blank = (fdu_metric(p) for p in (code_json, comment_json, blank_json))
    fdu = {path: (code[path], comment.get(path, 0), blank.get(path, 0)) for path in code}
    both = sorted(set(tokei) & set(fdu))
    print(f"files: tokei {len(tokei)}, fdu {len(fdu)}, both {len(both)}")
    print(f"only tokei: {len(set(tokei) - set(fdu))}, only fdu: {len(set(fdu) - set(tokei))}")
    for name, rows in (("tokei", tokei), ("fdu", fdu)):
        totals = tuple(sum(counts[i] for counts in rows.values()) for i in range(3))
        print(f"{name} totals (code, comment, blank): {totals}")
    agree = 0
    apart = [0, 0, 0]
    signs: Counter[tuple[int, ...]] = Counter()
    with open_atomic(out_tsv, "w") as out:
        out.write(
            "path\tfdu_code\tfdu_comment\tfdu_blank\ttokei_code\ttokei_comment\ttokei_blank\n"
        )
        for path in both:
            f, t = fdu[path], tokei[path]
            if f == t:
                agree += 1
                continue
            delta = [f[i] - t[i] for i in range(3)]
            for i in range(3):
                apart[i] += abs(delta[i])
            signs[tuple((d > 0) - (d < 0) for d in delta)] += 1
            out.write(f"{path}\t{f[0]}\t{f[1]}\t{f[2]}\t{t[0]}\t{t[1]}\t{t[2]}\n")
    print(f"files agreeing on all three: {agree} of {len(both)}")
    print(f"lines apart (code, comment, blank): {apart}")
    print("sign of fdu - tokei (code, comment, blank): files")
    for sign, count in signs.most_common():
        print(f"  {sign}: {count}")


if __name__ == "__main__":
    main()

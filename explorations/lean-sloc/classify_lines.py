"""Assign each line fdu and tokei classify differently to the construct that explains it.

Usage:
    python3 -I classify_lines.py LINES_TSV OUT_TSV

Reads LINES_TSV, alllines.py's output, and writes it to OUT_TSV with a `construct`
column, by these rules in order:

    blank-in-string   fdu says code and tokei says blank, on a line of whitespace only:
                      a blank line inside a multi-line string.
    code-after-close  fdu says code and tokei says comment, and the line begins, after
                      its indentation, with a `-/` followed by text that is not a
                      string's closing `"`: code after a multi-line comment closes. A
                      `-/` later in a line is in Mathlib's residual always in a string.
    marker-in-string  anything else: a line in or after a string that holds a comment
                      marker, which tokei, reading no Lean strings, takes as a comment.

The rules are a reading aid, not an oracle: the evidence document says how the
assignments were checked. Prints the count of each construct. Writes nothing else; name
an OUT_TSV outside the checkout. Written for
docs/project/research/evidence/lean-sloc-mathlib-2026-12-01.md.
"""

from __future__ import annotations

import sys
from collections import Counter
from pathlib import Path

# The repository root, for the shared atomic writer in scripts/atomic_write.py.
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from scripts.atomic_write import open_atomic


def construct(fdu_class: str, tokei_class: str, text: str) -> str:
    if fdu_class == "code" and tokei_class == "blank" and not text.strip():
        return "blank-in-string"
    after = text.strip().removeprefix("-/").strip()
    if (
        fdu_class == "code"
        and tokei_class == "comment"
        and text.strip().startswith("-/")
        and after
        and not after.startswith('"')
    ):
        return "code-after-close"
    return "marker-in-string"


def main() -> None:
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    lines_tsv, out_tsv = sys.argv[1:]
    with open(lines_tsv, encoding="utf-8") as handle:
        header, *rows = handle.read().splitlines()
    counts: Counter[str] = Counter()
    with open_atomic(out_tsv, "w") as out:
        out.write(f"{header}\tconstruct\n")
        for row in rows:
            _path, _line, fdu_class, tokei_class, text = row.split("\t", 4)
            name = construct(fdu_class, tokei_class, text)
            counts[name] += 1
            out.write(f"{row}\t{name}\n")
    for name, count in counts.most_common():
        print(f"{name}: {count}")
    print(f"lines: {sum(counts.values())}")


if __name__ == "__main__":
    main()

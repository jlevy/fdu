"""List Lean lines that hold a comment marker in a string inside braces.

Usage:
    python3 -I brace_search.py CORPUS_ROOT OUT_TSV

Inside an interpolated string, `{…}` is a term that may hold strings of its own, and fdu
reads the whole interpolated string as one plain string. A comment marker in a string
nested that way is where the two could part, so this lists every line of every `.lean`
file under CORPUS_ROOT on which a `{` is followed, before the next `}`, by a double-quoted
string holding `--`, `/-`, or `-/`. A match is a candidate to read, not a misread: the
evidence document says which of them change a count.

Writes OUT_TSV, the path, line number, and text of each match, and prints the count.
Writes nothing else; name an OUT_TSV outside the checkout. Written for
docs/project/research/evidence/lean-sloc-mathlib-2026-12-01.md.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

# The repository root, for the shared atomic writer in scripts/atomic_write.py.
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from scripts.atomic_write import open_atomic

# `{`, then anything but `}`, then a string holding a marker, before the next `}`.
NESTED_MARKER = re.compile(r'\{[^}]*"[^"\n]*(?:--|/-|-/)[^"\n]*"')


def main() -> None:
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    root, out_tsv = Path(sys.argv[1]), sys.argv[2]
    matches: list[tuple[str, int, str]] = []
    for path in sorted(root.rglob("*.lean")):
        if ".git" in path.relative_to(root).parts:
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        for number, line in enumerate(text.splitlines(), start=1):
            if NESTED_MARKER.search(line):
                matches.append((path.relative_to(root).as_posix(), number, line.strip()))
    with open_atomic(out_tsv, "w") as out:
        out.write("path\tline\ttext\n")
        for path, number, line in matches:
            out.write(f"{path}\t{number}\t{line}\n")
    print(f"lines with a marker in a string inside braces: {len(matches)}")


if __name__ == "__main__":
    main()

"""Find the first line on which fdu and tokei count a Lean file differently.

Usage:
    python3 -I firstdiff.py FDU_BIN CORPUS_ROOT DISAGREE_TSV OUT_TSV

Reads the paths in DISAGREE_TSV's first column (join.py's output), relative to
CORPUS_ROOT, and runs FDU_BIN and the `tokei` on PATH. Neither counter looks ahead, so the
counts of a file's first k lines are its cumulative counts at line k, and a binary search
over k finds the first line whose class differs. Writes OUT_TSV: each file's path, that
line's number, the class each tool gave it, and its text.

Each probe is a copy of a file's first k lines in a temporary directory, which is removed
on exit; fdu runs with `--cache off`. Writes nothing else; name an OUT_TSV outside the
checkout. About 40 tool runs a file. Written for
docs/project/research/evidence/lean-sloc-mathlib-2026-12-01.md.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

# The repository root, for the shared atomic writer in scripts/atomic_write.py.
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from scripts.atomic_write import open_atomic, write_bytes_atomic

Counts = tuple[int, int, int]
CLASSES = ("code", "comment", "blank")


def fdu_counts(fdu: str, probe_dir: Path) -> Counts:
    """fdu's (code, comment, blank) for every file under `probe_dir`."""
    command = [fdu, "--cache", "off", "--analyze", "code", "--view", "code"]
    out = subprocess.run(
        [*command, "--format", "json", "--quiet", str(probe_dir)],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    selected = json.loads(out)["reports"][0]["code"]["selected"]
    return (selected["code_lines"], selected["comment_lines"], selected["blank_lines"])


def tokei_counts(probe_file: Path) -> Counts:
    """tokei's (code, comments, blanks) for one Lean file."""
    out = subprocess.run(
        ["tokei", "--output", "json", str(probe_file)],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    lean = json.loads(out).get("Lean")
    return (lean["code"], lean["comments"], lean["blanks"]) if lean else (0, 0, 0)


def changed(after: Counts, before: Counts) -> str:
    """The class whose count grew from `before` to `after`."""
    return next((name for i, name in enumerate(CLASSES) if after[i] != before[i]), "?")


def main() -> None:
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    fdu, root, disagree, out_tsv = sys.argv[1:]
    with open(disagree) as handle:
        paths = [line.split("\t")[0] for line in handle.read().splitlines()[1:]]
    with tempfile.TemporaryDirectory() as probe, open_atomic(out_tsv, "w") as out:
        probe_dir = Path(probe)
        probe_file = probe_dir / "probe.lean"
        out.write("path\tline\tfdu_class\ttokei_class\ttext\n")
        for path in paths:
            lines = (Path(root) / path).read_bytes().split(b"\n")

            def counts(k: int, lines: list[bytes] = lines) -> tuple[Counts, Counts]:
                write_bytes_atomic(probe_file, b"\n".join(lines[:k]) + b"\n" if k else b"")
                return fdu_counts(fdu, probe_dir), tokei_counts(probe_file)

            low, high = 0, len(lines)
            while low < high:
                middle = (low + high) // 2
                f, t = counts(middle)
                if f == t:
                    low = middle + 1
                else:
                    high = middle
            (f1, t1), (f0, t0) = counts(low), counts(low - 1)
            text = lines[low - 1].decode("utf-8", "replace").replace("\t", " ")
            out.write(f"{path}\t{low}\t{changed(f1, f0)}\t{changed(t1, t0)}\t{text}\n")
            out.flush()


if __name__ == "__main__":
    main()

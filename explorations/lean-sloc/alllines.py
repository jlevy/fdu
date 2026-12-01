"""Classify every line of some Lean files with fdu and tokei and list where they differ.

Usage:
    python3 -I alllines.py FDU_BIN CORPUS_ROOT PATHS_FILE OUT_TSV

Reads the paths in PATHS_FILE, one per line, relative to CORPUS_ROOT, and runs FDU_BIN
and the `tokei` on PATH. Neither counter looks ahead, so the class each gives line k is
the change in its counts between the file's first k - 1 and first k lines. Writes
OUT_TSV: the path, number, both classes, and text of every line the two classify
differently.

Each probe is a copy of a file's first k lines in a temporary directory, which is removed
on exit; fdu runs with `--cache off`. Writes nothing else; name an OUT_TSV outside the
checkout. Two tool runs a line, so give it a short list (firstdiff.py first). Written for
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
    fdu, root, paths_file, out_tsv = sys.argv[1:]
    with open(paths_file) as handle:
        paths = [line for line in handle.read().splitlines() if line]
    with tempfile.TemporaryDirectory() as probe, open_atomic(out_tsv, "w") as out:
        probe_dir = Path(probe)
        probe_file = probe_dir / "probe.lean"
        out.write("path\tline\tfdu_class\ttokei_class\ttext\n")
        for path in paths:
            lines = (Path(root) / path).read_bytes().split(b"\n")
            if lines and lines[-1] == b"":
                lines.pop()
            f_before, t_before = (0, 0, 0), (0, 0, 0)
            for k in range(1, len(lines) + 1):
                write_bytes_atomic(probe_file, b"\n".join(lines[:k]) + b"\n")
                f_after, t_after = fdu_counts(fdu, probe_dir), tokei_counts(probe_file)
                f_class, t_class = changed(f_after, f_before), changed(t_after, t_before)
                if f_class != t_class:
                    text = lines[k - 1].decode("utf-8", "replace").replace("\t", " ")
                    out.write(f"{path}\t{k}\t{f_class}\t{t_class}\t{text}\n")
                    out.flush()
                f_before, t_before = f_after, t_after


if __name__ == "__main__":
    main()

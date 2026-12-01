"""Copy Lean files with one construct rewritten into a form fdu and tokei count alike.

Usage:
    python3 -I neutralize.py CORPUS_ROOT DISAGREE_TSV OUT_DIR TRANSFORM...

Reads the paths in DISAGREE_TSV's first column (join.py's output), relative to
CORPUS_ROOT, and writes each, with every named TRANSFORM applied, to the same relative
path under OUT_DIR. Counting OUT_DIR with both tools and joining again shows which files
that construct fully explains: a file that still differs holds something else too.
Writes nothing outside OUT_DIR; name one outside the checkout.

Transforms:
    close-split   text after a block comment's `-/` moves to a line of its own

Written for docs/project/research/evidence/lean-sloc-mathlib-2026-12-01.md.
"""

from __future__ import annotations

import re
import sys
from collections.abc import Callable
from pathlib import Path

# The repository root, for the shared atomic writer in scripts/atomic_write.py.
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from scripts.atomic_write import write_bytes_atomic

CLOSE_THEN_TEXT = re.compile(rb"-/([ \t]*[^\s])")


def close_split(text: bytes) -> bytes:
    """Break the line after every `-/` that has text after it."""
    return CLOSE_THEN_TEXT.sub(lambda match: b"-/\n" + match.group(1).lstrip(), text)


TRANSFORMS: dict[str, Callable[[bytes], bytes]] = {"close-split": close_split}


def main() -> None:
    if len(sys.argv) < 5 or any(name not in TRANSFORMS for name in sys.argv[4:]):
        sys.exit(__doc__)
    root, disagree, out_dir, *names = sys.argv[1:]
    with open(disagree) as handle:
        paths = [line.split("\t")[0] for line in handle.read().splitlines()[1:]]
    for path in paths:
        text = (Path(root) / path).read_bytes()
        for name in names:
            text = TRANSFORMS[name](text)
        target = Path(out_dir) / path
        target.parent.mkdir(parents=True, exist_ok=True)
        write_bytes_atomic(target, text)
    print(f"wrote {len(paths)} files under {out_dir}")


if __name__ == "__main__":
    main()

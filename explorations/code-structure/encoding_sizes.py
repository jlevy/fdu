"""Compare export encodings of one directory tree: nested, path rows, row arrays, columnar.

Usage: python3 -I encoding_sizes.py TREE OUTPUT_DIR

Walks TREE without following links and writes seven encodings to OUTPUT_DIR.
The nested, tabular, and SQLite forms retain directory names and parents, file
names, and apparent sizes. JSON Lines carries file paths and sizes only and
cannot represent empty directories. The script compresses each encoding with
gzip -6, zstd -3, and zstd -19 when available and prints a Markdown table. It measures encoding overhead only: no symbols, no line
counts, no timing. Written for the code-structure research brief
(docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md).
"""

from __future__ import annotations

import json
import os
import shutil
import sqlite3
import subprocess
import sys
from pathlib import Path

# The repository root, for the shared atomic writer in scripts/atomic_write.py.
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from scripts.atomic_write import open_atomic  # noqa: E402


def walk(root: str) -> tuple[list[tuple[int, int | None, str]], list[tuple[int, str, int]]]:
    dirs: list[tuple[int, int | None, str]] = []
    files: list[tuple[int, str, int]] = []
    dir_ids: dict[str, int] = {}
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames.sort()
        filenames.sort()
        parent = dir_ids.get(os.path.dirname(dirpath)) if dirpath != root else None
        did = len(dirs)
        dir_ids[dirpath] = did
        dirs.append((did, parent, os.path.basename(dirpath) if dirpath != root else "."))
        for name in filenames:
            try:
                size = os.lstat(os.path.join(dirpath, name)).st_size
            except OSError:
                continue
            files.append((did, name, size))
    return dirs, files


def write_encodings(dirs, files, out: str) -> list[str]:
    os.makedirs(out, exist_ok=True)
    compact = {"separators": (",", ":")}
    paths: dict[int, str] = {}
    for did, parent, name in dirs:
        paths[did] = name if parent is None else f"{paths[parent]}/{name}"

    children: dict[int, list[int]] = {d[0]: [] for d in dirs}
    files_by_dir: dict[int, list[tuple[str, int]]] = {d[0]: [] for d in dirs}
    for did, parent, _ in dirs:
        if parent is not None:
            children[parent].append(did)
    for did, name, size in files:
        files_by_dir[did].append((name, size))

    def nest(did: int) -> dict:
        node = {"name": dirs[did][2], "type": "Folder", "children": []}
        node["children"].extend(nest(c) for c in children[did])
        node["children"].extend(
            {"name": n, "type": "File", "attributes": {"bytes": s}} for n, s in files_by_dir[did]
        )
        return node

    sys.setrecursionlimit(100_000)
    written = []

    def dump(name: str, value) -> None:
        with open_atomic(os.path.join(out, name), "w") as fh:
            json.dump(value, fh, **compact)
        written.append(name)

    dump("nested.json", nest(0))

    # The minimal d3 `hierarchy` form: a name, children for folders, a value for files.
    def nest_minimal(did: int) -> dict:
        kids: list = [nest_minimal(c) for c in children[did]]
        kids.extend({"name": n, "value": s} for n, s in files_by_dir[did])
        return {"name": dirs[did][2], "children": kids}

    dump("nested-minimal.json", nest_minimal(0))

    # Metabrowser's compact rollup shape: folders as objects, files as positional entries.
    def nest_positional(did: int) -> dict:
        return {
            "name": dirs[did][2],
            "dirs": [nest_positional(c) for c in children[did]],
            "files": [[n, s] for n, s in files_by_dir[did]],
        }

    dump("nested-positional.json", nest_positional(0))

    with open_atomic(os.path.join(out, "paths.jsonl"), "w") as fh:
        for did, name, size in files:
            fh.write(json.dumps({"path": f"{paths[did]}/{name}", "bytes": size}, **compact) + "\n")
    written.append("paths.jsonl")

    parents = [d[1] if d[1] is not None else -1 for d in dirs]
    dump(
        "rows.json",
        {
            "dirs": {"cols": ["parent", "name"], "rows": [[p, d[2]] for p, d in zip(parents, dirs)]},
            "files": {"cols": ["dir", "name", "bytes"], "rows": [list(f) for f in files]},
        },
    )
    dump(
        "columnar.json",
        {
            "dirs": {"parent": parents, "name": [d[2] for d in dirs]},
            "files": {
                "dir": [f[0] for f in files],
                "name": [f[1] for f in files],
                "bytes": [f[2] for f in files],
            },
        },
    )

    db = os.path.join(out, "tables.sqlite")
    if os.path.exists(db):
        os.remove(db)
    con = sqlite3.connect(db)
    con.execute("create table dirs(id integer primary key, parent integer, name text)")
    con.execute("create table files(dir integer, name text, bytes integer)")
    con.executemany("insert into dirs values(?,?,?)", dirs)
    con.executemany("insert into files values(?,?,?)", files)
    con.commit()
    con.execute("vacuum")
    con.close()
    written.append("tables.sqlite")
    return written


def compressed_size(path: str, argv: list[str]) -> int | None:
    if shutil.which(argv[0]) is None:
        return None
    with open(path, "rb") as src:
        result = subprocess.run(argv, stdin=src, capture_output=True, check=True)
    return len(result.stdout)


def main() -> None:
    root, out = sys.argv[1], sys.argv[2]
    dirs, files = walk(root)
    names = write_encodings(dirs, files, out)
    print(f"{len(dirs):,} directories, {len(files):,} files\n")
    print("paths.jsonl carries files only and omits explicit directory records.\n")
    print("| Encoding | Raw | gzip -6 | zstd -3 | zstd -19 |")
    print("| --- | ---: | ---: | ---: | ---: |")
    mb = lambda n: "—" if n is None else f"{n / 1e6:.2f} MB"  # noqa: E731
    for name in names:
        path = os.path.join(out, name)
        sizes = [
            os.path.getsize(path),
            compressed_size(path, ["gzip", "-6", "-c"]),
            compressed_size(path, ["zstd", "-3", "-c", "-q"]),
            compressed_size(path, ["zstd", "-19", "-c", "-q"]),
        ]
        print(f"| {name} | " + " | ".join(mb(s) for s in sizes) + " |")


if __name__ == "__main__":
    main()

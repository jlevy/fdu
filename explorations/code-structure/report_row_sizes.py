"""Decompose the size of an fdu list report: whitespace, field count, and layout.

Usage:
    fdu PATH --view list --analyze=code --sort code_lines --format json --limit all > list.json
    python3 -I report_row_sizes.py list.json

Re-encodes the rows of one fdu JSON list report five ways and prints a Markdown table
of raw and gzip -6 sizes, so a size comparison can say how much of a difference comes
from indentation, how much from dropping fields, and how much from row versus columnar
layout. Writes nothing. Written for the code-structure research brief
(docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md).
"""

from __future__ import annotations

import gzip
import json
import sys

COMPACT = {"separators": (",", ":")}
SIX = ("path", "kind", "bytes", "files", "sort_value", "file_type")


def flatten(row: dict, prefix: str = "") -> dict:
    """Flatten nested objects into dotted keys, so every field becomes one column."""
    out: dict = {}
    for key, value in row.items():
        name = f"{prefix}{key}"
        if isinstance(value, dict):
            out.update(flatten(value, f"{name}."))
        else:
            out[name] = value
    return out


def columns(rows: list[dict]) -> dict[str, list]:
    names: list[str] = []
    for row in rows:
        for key in row:
            if key not in names:
                names.append(key)
    return {name: [row.get(name) for row in rows] for name in names}


def six_fields(row: dict) -> dict:
    classification = row.get("classification") or {}
    picked = {key: row.get(key) for key in SIX[:-1]}
    picked["file_type"] = classification.get("file_type")
    return picked


def main() -> None:
    path = sys.argv[1]
    with open(path, "rb") as fh:
        written = fh.read()
    doc = json.loads(written)
    (report,) = doc["reports"]
    rows = report["files"]

    def without_rows(replacement) -> bytes:
        header = {**doc, "reports": [{**report, "files": replacement}]}
        return json.dumps(header, **COMPACT).encode()

    encodings = [
        ("List JSON as written (indented)", written),
        ("Same JSON, whitespace removed", json.dumps(doc, **COMPACT).encode()),
        ("Same answer, every field, columnar", without_rows(columns([flatten(r) for r in rows]))),
        ("Six fields, row objects", json.dumps([six_fields(r) for r in rows], **COMPACT).encode()),
        ("Six fields, columnar", json.dumps(columns([six_fields(r) for r in rows]), **COMPACT).encode()),
    ]

    print(f"{len(rows):,} rows; six fields are {', '.join(SIX)}\n")
    print("| Encoding | Raw | gzip -6 |")
    print("| --- | ---: | ---: |")
    for name, data in encodings:
        print(f"| {name} | {len(data):,} B | {len(gzip.compress(data, 6)):,} B |")


if __name__ == "__main__":
    main()

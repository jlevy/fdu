"""Replay a public prepared Python graph against its inventory and CPython facts."""

from __future__ import annotations

import argparse
import io
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_python_corpus import native
from graph_verify import PYTHON_PROJECTION, PYTHON_UNIT, verify_document, verify_json_lines
from qualify_captured_python_graph_revisions import (
    native_records,
    validate_export_shapes,
    validate_graph_shape,
)
from qualify_captured_python_module_inventory import (
    canonical,
    digest,
    strict_json,
    write_text_atomic,
)
from qualify_prepared_metadata_graph import against_capture, require


def entity_facts(rows, file_key):
    anchors = {row["key"]: row["start"] for row in rows}
    return [
        (
            row["entity_kind"],
            row["name"],
            row["async"],
            None if row["parent"] == file_key else anchors[row["parent"]],
            row["start"],
            row["end"],
            row["name_start"],
            row["name_end"],
            row["header_end"],
        )
        for row in rows
    ]


def cpython_facts(source, filename="source.py"):
    require(
        sys.implementation.name == "cpython"
        and sys.version_info[:3] == (3, 12, 13)
        and sys.version_info.releaselevel == "final"
        and sys.flags.optimize == 0,
        "the declaration oracle requires CPython 3.12.13 with assertions enabled",
    )
    rows, failure, count = native(source, filename)
    require(
        failure is None and count == len(rows),
        f"{filename}: independent declaration replay failed: {failure or count}",
    )
    kinds = {start: kind for kind, _, _, start, *_ in rows}
    projected = []
    for kind, name, owner, *ranges in rows:
        entity_kind = kind
        if kind != "class":
            entity_kind = "function"
            if kinds.get(owner) == "class":
                entity_kind = "constructor" if name == "__init__" else "method"
        projected.append((entity_kind, name, kind == "async_function", owner, *ranges))
    return projected


def compare_capture_scope(python_scope, metadata_scope):
    require(
        python_scope.get("projection") == PYTHON_PROJECTION
        and python_scope.get("analyze") == [PYTHON_UNIT],
        "expected the prepared Python declaration projection and analysis unit",
    )
    require(
        metadata_scope.get("projection") == "retained-directories-and-regular-files"
        and metadata_scope.get("analyze") == [],
        "expected the prepared metadata projection without an analysis unit",
    )
    metadata_fields = {"projection", "analyze"}
    python_fields = metadata_fields | {"offsets", "declaration_kinds", "links", "admission_limits"}
    require(
        canonical({key: value for key, value in python_scope.items() if key not in python_fields})
        == canonical(
            {key: value for key, value in metadata_scope.items() if key not in metadata_fields}
        ),
        "captured scope differs between Python and metadata",
    )


def compare_capture_encodings(document_raw, lines, metadata_raw, complete):
    document = strict_json(document_raw)
    metadata = strict_json(metadata_raw)
    validate_graph_shape(metadata, "document", "metadata.json")
    require(verify_document(metadata) is True, "metadata inventory lost completeness")
    require(verify_document(document) is complete, "unexpected Python document completeness")
    require(
        verify_json_lines(io.StringIO(lines.decode("utf-8"))) is complete,
        "unexpected Python stream completeness",
    )
    records = native_records(lines)
    from_lines = {
        "schema": records[0]["schema"],
        "inventory": records[0]["inventory"],
        "nodes": [row["node"] for row in records if row["record"] == "node"],
        "edges": [row["edge"] for row in records if row["record"] == "edge"],
        "summary": records[-1]["summary"],
    }
    require(
        against_capture(document) == against_capture(from_lines),
        "Python graph encodings differ",
    )
    against_capture(metadata)
    for field in ("snapshot", "revision", "roots"):
        require(
            canonical(document["inventory"][field]) == canonical(metadata["inventory"][field]),
            f"capture {field} differs",
        )
    compare_capture_scope(document["inventory"]["scope"], metadata["inventory"]["scope"])
    path_nodes = [
        {key: value for key, value in node.items() if key != "coverage"}
        for node in document["nodes"]
        if node["kind"] != "entity"
    ]
    require(
        canonical({node["key"]: node for node in path_nodes})
        == canonical({node["key"]: node for node in metadata["nodes"]}),
        "Python and metadata paths or retained file facts differ",
    )
    return document


def qualify(phase, document_raw, lines, metadata_raw, source, facts):
    complete = phase == "complete"
    document = compare_capture_encodings(document_raw, lines, metadata_raw, complete)
    files = {node["path"]: node for node in document["nodes"] if node["kind"] == "file"}
    require(set(files) == {"source.py", "notes.txt"}, "unexpected fixture inventory")
    require(files["source.py"]["attrs"]["size"] == len(source), "source byte size differs")
    require(
        files["notes.txt"]["coverage"][0]["outcome"] == "inapplicable",
        "text file was analyzed",
    )
    status = files["source.py"]["coverage"][0]
    expected = {
        "complete": {"outcome": "complete"},
        "capped": {"outcome": "capped", "stage": "admission", "reason": "source_bytes"},
        "unread": {"outcome": "unread", "stage": "source", "reason": "io_error"},
    }
    require(
        {key: value for key, value in status.items() if key not in ("producer", "unit")}
        == expected[phase],
        "source outcome differs",
    )
    entities = [node for node in document["nodes"] if node["kind"] == "entity"]
    require(
        entity_facts(entities, files["source.py"]["key"]) == (facts if complete else []),
        "ordered original declaration spans, names or owners differ from CPython",
    )
    unit = document["summary"]["coverage"]["units"][0]
    require(
        unit["bytes_read"] == (len(source) if complete else 0),
        "source read accounting differs",
    )
    return {
        "complete": complete,
        "files": len(files),
        "declarations": len(entities),
        "document_sha256": digest(document_raw),
        "jsonl_sha256": digest(lines),
        "metadata_sha256": digest(metadata_raw),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exports", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    phases = ("complete", "capped", "unread")
    exports = {
        phase: tuple(
            (args.exports / phase / name).read_bytes() for name in ("graph.json", "graph.jsonl")
        )
        for phase in phases
    }
    validate_export_shapes(exports)
    source = (args.exports / "source.py").read_bytes()
    facts = cpython_facts(source)
    require(len(facts) == 5, "native control fixture changed")
    result = {
        "schema": 1,
        "source_sha256": digest(source),
        "cpython_version": sys.version.split()[0],
        "phases": {
            phase: qualify(
                phase,
                *exports[phase],
                (args.exports / phase / "metadata.json").read_bytes(),
                source,
                facts,
            )
            for phase in phases
        },
    }
    write_text_atomic(args.output, canonical(result) + "\n")


if __name__ == "__main__":
    main()

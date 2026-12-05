"""Check the retained Python graph after warm reuse, one edit, and deletion."""

from __future__ import annotations

import argparse
import ast
import json
import sys
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_python_corpus import KINDS
from graph_schema import graph_schema
from graph_verify import verify_document
from qualify_captured_python_cross_file_graph import (
    PRODUCER,
    qualify_stream,
    with_authored_links,
)
from qualify_captured_python_module_inventory import (
    canonical,
    digest,
    file_key,
    strict_json,
    write_text_atomic,
)
from qualify_retained_python_graph import expected_graph_from_sources

PACKAGE = "src/pkg/"
CHILD = PACKAGE + "child.py"
BASE = PACKAGE + "base.py"
PACKAGE_INIT = PACKAGE + "__init__.py"
ORIGINALS = {
    PACKAGE_INIT: b"# package\n",
    BASE: b"class Base: pass\n",
    CHILD: b"from .base import Base\nclass Child(Base): pass\n",
}
PHASES = {
    "cold": (ORIGINALS, list(ORIGINALS)),
    "warm": (ORIGINALS, []),
    "edited": (ORIGINALS | {BASE: b"class Replacement: pass\n"}, [BASE]),
    "deleted": ({path: raw for path, raw in ORIGINALS.items() if path != BASE}, []),
    "frozen": (ORIGINALS, []),
}


def class_target(sources):
    """Evaluate the fixture's written import through CPython's syntax tree."""
    imported, child = ast.parse(sources[CHILD], filename=CHILD).body
    if (
        not isinstance(imported, ast.ImportFrom)
        or imported.level != 1
        or len(imported.names) != 1
        or not isinstance(child, ast.ClassDef)
        or len(child.bases) != 1
        or not isinstance(child.bases[0], ast.Name)
    ):
        raise ValueError("fixture no longer has one direct imported class base")
    imported_name = imported.names[0]
    if child.bases[0].id != (imported_name.asname or imported_name.name):
        raise ValueError("fixture base does not use the imported name")
    target_path = PurePosixPath(CHILD).parent / f"{imported.module}.py"
    target_source = sources.get(target_path.as_posix())
    if target_source is None:
        return "missing_local", None
    classes = [
        node
        for node in ast.parse(target_source, filename=str(target_path)).body
        if isinstance(node, ast.ClassDef) and node.name == imported_name.name
    ]
    if len(classes) != 1:
        return "no_unique_source_class", None
    return "linked", (target_path, classes[0].name)


def expected_phase(sources):
    files = [
        {
            "path": path,
            "file_key": file_key(PurePosixPath(path)),
            "sha256": digest(raw),
            "cpython_declarations": sum(
                type(node) in KINDS for node in ast.walk(ast.parse(raw, filename=path))
            ),
        }
        for path, raw in sources.items()
    ]
    nodes, edges, _ = expected_graph_from_sources(
        files, lambda path: sources[path.as_posix()], PRODUCER
    )
    outcome, target = class_target(sources)
    if target is None:
        return outcome, nodes, edges

    path, name = target
    [target_node] = [
        node
        for node in nodes.values()
        if node.get("file") == file_key(path) and node["name"] == name
    ]
    [(origin, ordinal)] = edges
    edge = edges[origin, ordinal]
    projection = {
        "files": [
            {
                "file": CHILD,
                "bases": [
                    {
                        "class_start": nodes[origin]["start"],
                        "base_ordinal": ordinal,
                        "span": [edge["start"], edge["end"]],
                        "outcome": outcome,
                        "target": {
                            "file": path.as_posix(),
                            "file_key": target_node["file"],
                            "class_start": target_node["start"],
                        },
                    }
                ],
            }
        ],
    }
    linked, _ = with_authored_links(nodes, edges, projection)
    return outcome, nodes, linked


def native_exports(root):
    return {
        phase: ((root / f"{phase}.json").read_bytes(), (root / f"{phase}.jsonl").read_bytes())
        for phase in PHASES
    }


def native_records(raw):
    if not raw.endswith(b"\n"):
        raise ValueError("native graph stream lacks a complete terminating line")
    return [strict_json(line) for line in raw[:-1].decode("utf-8").split("\n")]


def validate_export_shapes(exports):
    from jsonschema.validators import validator_for

    document_schema, record_schema = (graph_schema(shape) for shape in ("document", "record"))
    document_validator = validator_for(document_schema)(document_schema)
    record_validator = validator_for(record_schema)(record_schema)
    for phase, (document, jsonl) in exports.items():
        error = next(document_validator.iter_errors(strict_json(document)), None)
        if error is not None:
            raise ValueError(f"{phase}.json: {error.message}")
        for number, record in enumerate(native_records(jsonl), start=1):
            error = next(record_validator.iter_errors(record), None)
            if error is not None:
                raise ValueError(f"{phase}.jsonl:{number}: {error.message}")


def qualify_revisions(raw, exports):
    if exports.keys() != PHASES.keys():
        raise ValueError("native graph exports must cover every revision phase")
    if not raw.endswith(b"\n"):
        raise ValueError("retained revision receipt lacks a complete terminating line")
    runs = [strict_json(line) for line in raw.decode("utf-8", errors="strict").splitlines()]
    if [run["phase"] for run in runs] != list(PHASES):
        raise ValueError("retained revision receipt omitted, reordered, or repeated a phase")
    summary = {}
    for run in runs:
        phase = run["phase"]
        sources, reads = PHASES[phase]
        outcome, nodes, edges = expected_phase(sources)
        if run["source_reads"] != reads or run["authored_outcome"] != outcome:
            raise ValueError(f"{phase}: retained reads or authored outcome differ")

        document, jsonl = exports[phase]
        qualify_stream(jsonl, nodes, edges)
        rows = native_records(jsonl)
        if canonical(rows) != canonical(run["graph"]):
            raise ValueError(f"{phase}: native graph stream differs from the revision receipt")
        value = strict_json(document)
        if not verify_document(value):
            raise ValueError(f"{phase}: native graph document claims partial coverage")
        expected = {
            "schema": rows[0]["schema"],
            "inventory": rows[0]["inventory"],
            "nodes": [row["node"] for row in rows[1:-1] if row["record"] == "node"],
            "edges": [row["edge"] for row in rows[1:-1] if row["record"] == "edge"],
            "summary": rows[-1]["summary"],
        }
        if canonical(value) != canonical(expected):
            raise ValueError(f"{phase}: native graph document differs from the ordered stream")
        if phase in ("warm", "frozen") and exports[phase] != exports["cold"]:
            raise ValueError(f"{phase}: unchanged capture native bytes differ")

        graph = ("\n".join(canonical(record) for record in rows) + "\n").encode()
        summary[phase] = {
            "source_reads": reads,
            "authored_outcome": outcome,
            "source_files": len(sources),
            "source_bytes": sum(map(len, sources.values())),
            "nodes": len(nodes),
            "edges": len(edges),
            "coverage": value["summary"]["coverage"],
            "graph_sha256": digest(graph),
            "document_sha256": digest(document),
            "jsonl_sha256": digest(jsonl),
        }
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runner-output", type=Path, required=True)
    parser.add_argument("--exports-dir", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if (
        not __debug__
        or sys.implementation.name != "cpython"
        or sys.version_info[:3] != (3, 12, 13)
    ):
        parser.error("qualification requires CPython 3.12.13 without optimization")
    inputs = [args.runner_output]
    inputs.extend(
        args.exports_dir / f"{phase}.{extension}"
        for phase in PHASES
        for extension in ("json", "jsonl")
    )
    if args.output.resolve() in {path.resolve() for path in inputs}:
        parser.error("qualification output must differ from every runner output")
    raw = args.runner_output.read_bytes()
    exports = native_exports(args.exports_dir)
    validate_export_shapes(exports)
    summary = qualify_revisions(raw, exports)
    result = {
        "schema": "fdu-captured-python-graph-revision-qualification/1",
        "exact": True,
        "runner_output_sha256": digest(raw),
        "phases": summary,
    }
    write_text_atomic(args.output, json.dumps(result, indent=2) + "\n")
    print(canonical({"exact": True, "phases": summary}))


if __name__ == "__main__":
    main()

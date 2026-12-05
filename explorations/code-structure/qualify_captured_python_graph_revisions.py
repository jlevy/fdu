"""Check the retained Python graph after warm reuse, one edit, and deletion."""

from __future__ import annotations

import argparse
import ast
import json
import sys
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_python_corpus import KINDS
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


def qualify_revisions(raw):
    if not raw.endswith(b"\n"):
        raise ValueError("retained revision receipt lacks a complete terminating line")
    runs = [strict_json(line) for line in raw.decode("utf-8", errors="strict").splitlines()]
    if [run["phase"] for run in runs] != list(PHASES):
        raise ValueError("retained revision receipt omitted, reordered, or repeated a phase")
    summary = {}
    original_graph = None
    for run in runs:
        phase = run["phase"]
        sources, reads = PHASES[phase]
        outcome, nodes, edges = expected_phase(sources)
        if run["source_reads"] != reads or run["authored_outcome"] != outcome:
            raise ValueError(f"{phase}: retained reads or authored outcome differ")
        graph = ("\n".join(canonical(record) for record in run["graph"]) + "\n").encode()
        qualify_stream(graph, nodes, edges)
        if phase == "cold":
            original_graph = graph
        elif phase in ("warm", "frozen") and graph != original_graph:
            raise ValueError(f"{phase}: unchanged capture graph differs")
        summary[phase] = {
            "source_reads": reads,
            "authored_outcome": outcome,
            "nodes": len(nodes),
            "edges": len(edges),
            "graph_sha256": digest(graph),
        }
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runner-output", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if (
        not __debug__
        or sys.implementation.name != "cpython"
        or sys.version_info[:3] != (3, 12, 13)
    ):
        parser.error("qualification requires CPython 3.12.13 without optimization")
    if args.output.resolve() == args.runner_output.resolve():
        parser.error("qualification output must differ from the runner output")
    raw = args.runner_output.read_bytes()
    summary = qualify_revisions(raw)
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

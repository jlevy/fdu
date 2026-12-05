"""Check a streamed retained class graph against original files and report keys."""

import hashlib
import json
import os
from pathlib import Path, PurePosixPath

from collect_python_module_class_links import class_links
from compare_python_corpus import native
from graph_verify import verify_json_lines


def display_path(path):
    return str(Path(*path.parts)) if path.parts else ""


def path_key(prefix, path):
    return f"{prefix}:r0:u:{os.fsencode(display_path(path)).hex()}"


def expected_graph(report_files, originals, producer):
    return expected_graph_from_sources(
        report_files, lambda path: (originals / Path(*path.parts)).read_bytes(), producer
    )


def expected_graph_from_sources(report_files, read_source, producer):
    nodes, edges = {}, {}
    directories = {PurePosixPath()}
    classes = 0
    for file in report_files:
        path = PurePosixPath(file["path"])
        directories.update(path.parents)
        name = display_path(path)
        key = file["file_key"]
        nodes[key] = {
            "key": key,
            "kind": "file",
            "root": "r0",
            "path": name,
            "parent": path_key("d", path.parent),
            "coverage": [{"producer": producer, "outcome": "complete"}],
        }
        source = read_source(path)
        if hashlib.sha256(source).hexdigest() != file["sha256"]:
            raise ValueError(
                f"{path}: staged original bytes changed before graph verification"
            )
        declarations, error, count = native(source, file["path"])
        if error is not None or count != file["cpython_declarations"]:
            raise ValueError(f"{path}: original declaration population differs")
        class_starts = set()
        for row in declarations:
            kind, name, owner, start, end, name_start, name_end, header_end = row
            if kind != "class" or owner is not None:
                continue
            class_starts.add(start)
            entity_key = f"e:{key}:{start}"
            nodes[entity_key] = {
                "key": entity_key,
                "kind": "entity",
                "file": key,
                "parent": key,
                "entity_kind": "class",
                "name": name,
                "producer": producer,
                "start": start,
                "end": end,
                "name_start": name_start,
                "name_end": name_end,
                "header_end": header_end,
            }
            classes += 1
        for base in class_links(source, file["path"]):
            owner = base["class_start"]
            if owner not in class_starts:
                continue
            ordinal = base["base_ordinal"]
            start, end = base["span"]
            outcome = base["outcome"]
            origin = f"e:{key}:{owner}"
            edge = {
                "from": origin,
                "kind": "inherits",
                "text": source[start:end].decode("utf-8"),
                "resolution": "unresolved",
                "binding_outcome": outcome,
                "producer": producer,
                "base_ordinal": ordinal,
                "start": start,
                "end": end,
            }
            if outcome == "authored_class":
                target = base["target_class_start"]
                if target not in class_starts:
                    raise ValueError(
                        f"{path}: source oracle target is outside graph scope"
                    )
                edge.update(to=f"e:{key}:{target}", resolution="resolved")
            elif outcome == "multiple_writes":
                edge["resolution"] = "ambiguous"
            edges[origin, ordinal] = edge
    for path in directories:
        key = path_key("d", path)
        nodes[key] = {
            "key": key,
            "kind": "dir",
            "root": "r0",
            "path": display_path(path),
            "parent": path_key("d", path.parent) if path.parts else None,
        }
    return nodes, edges, classes


def qualify_graph(stream, report_files, originals, producer):
    if not verify_json_lines(stream):
        raise ValueError("retained class graph claims partial coverage")
    stream.seek(0)
    header = json.loads(next(stream))
    expected_header = {
        "record": "header",
        "schema": "fdu.graph/1",
        "inventory": {
            "roots": [{"key": "r0", "label": "python-corpus"}],
            "revision": "retained-class-proof",
            "scope": {"selection": "python-file-owned-classes-and-bases"},
            "producers": [{"id": producer, "version": 1}],
        },
    }
    if json.dumps(header, sort_keys=True) != json.dumps(
        expected_header, sort_keys=True
    ):
        raise ValueError("retained class graph has the wrong capture scope")
    expected_nodes, expected_edges, classes = expected_graph(
        report_files, originals, producer
    )
    counts = {
        "files": len(report_files),
        "classes": classes,
        "nodes": len(expected_nodes),
        "edges": len(expected_edges),
        "resolved_edges": sum("to" in edge for edge in expected_edges.values()),
    }
    for line in stream:
        if not line.endswith("\n"):
            raise ValueError("retained class graph has a partial record")
        record = json.loads(line)
        if record["record"] == "summary":
            if expected_nodes or expected_edges:
                raise ValueError("retained class graph omitted nodes or class bases")
            return counts
        if record["record"] == "node":
            row = record["node"]
            key = row["key"]
            original = expected_nodes.pop(key, None)
        else:
            row = record["edge"]
            key = (row["from"], row.get("base_ordinal"))
            original = expected_edges.pop(key, None)
        if json.dumps(row, sort_keys=True) != json.dumps(original, sort_keys=True):
            raise ValueError(
                f"{key}: graph record differs from original source or report"
            )
    raise ValueError("retained class graph has no terminal summary")

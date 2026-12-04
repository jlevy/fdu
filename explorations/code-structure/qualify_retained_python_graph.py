"""Check a streamed retained class graph against original files and report keys."""

import hashlib
import json
import os
from pathlib import Path, PurePosixPath

from compare_python_corpus import native
from graph_verify import verify_json_lines


def display_path(path):
    return str(Path(*path.parts)) if path.parts else ""


def path_key(prefix, path):
    return f"{prefix}:r0:u:{os.fsencode(display_path(path)).hex()}"


def expected_nodes(report_files, originals, producer):
    nodes = {}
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
        source = (originals / Path(*path.parts)).read_bytes()
        if hashlib.sha256(source).hexdigest() != file["sha256"]:
            raise ValueError(
                f"{path}: staged original bytes changed before graph verification"
            )
        declarations, error, count = native(source, file["path"])
        if error is not None or count != file["cpython_declarations"]:
            raise ValueError(f"{path}: original declaration population differs")
        for row in declarations:
            kind, name, owner, start, end, name_start, name_end, header_end = row
            if kind != "class" or owner is not None:
                continue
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
    for path in directories:
        key = path_key("d", path)
        nodes[key] = {
            "key": key,
            "kind": "dir",
            "root": "r0",
            "path": display_path(path),
            "parent": path_key("d", path.parent) if path.parts else None,
        }
    return nodes, classes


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
            "scope": {"selection": "python-file-owned-classes"},
            "producers": [{"id": producer, "version": 1}],
        },
    }
    if json.dumps(header, sort_keys=True) != json.dumps(
        expected_header, sort_keys=True
    ):
        raise ValueError("retained class graph has the wrong capture scope")
    expected, classes = expected_nodes(report_files, originals, producer)
    nodes = len(expected)
    for line in stream:
        if not line.endswith("\n"):
            raise ValueError("retained class graph has a partial record")
        record = json.loads(line)
        if record["record"] == "summary":
            if expected:
                raise ValueError("retained class graph omitted report or class nodes")
            return {"files": len(report_files), "classes": classes, "nodes": nodes}
        if record["record"] != "node":
            raise ValueError(
                "class-only graph unexpectedly contains a relationship record"
            )
        node = record["node"]
        original = expected.pop(node["key"], None)
        if json.dumps(node, sort_keys=True) != json.dumps(original, sort_keys=True):
            raise ValueError(
                f"{node['key']}: graph node differs from original source or report"
            )
    raise ValueError("retained class graph has no terminal summary")

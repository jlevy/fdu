"""Project actual Python observer declarations into a diagnostic draft graph.

The independent CPython rows remain the denominator. This replay does not invoke a
production graph writer or measure capture identity, imports, or references.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

# Isolated Python does not add either directory to sys.path.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))

from atomic_write import open_atomic, write_text_atomic
from graph_verify import COVERAGE_OUTCOMES, SCHEMA, verify_document, verify_json_lines

ROOT = "r0"
PRODUCER = "diagnostic.python-receipt"
DECLARATION_FIELDS = [
    "kind",
    "name",
    "parent",
    "start",
    "end",
    "name_start",
    "name_end",
    "header_end",
]


def path_key(kind, path):
    return f"{kind}:{ROOT}:u:{path.encode('utf-8').hex()}"


def entity_key(file_key, start):
    return f"e:{file_key}:{start}"


def build_graph(receipt, receipt_digest):
    manifest = receipt["manifest"]
    files = receipt["files"]
    if not files or manifest["declaration_fields"] != DECLARATION_FIELDS:
        raise ValueError("expected a nonempty Python declaration receipt")
    directories = {
        "": {"key": path_key("d", ""), "kind": "dir", "root": ROOT, "path": "", "parent": None}
    }
    nodes = []
    counts = Counter()
    for row in files:
        path = row["path"]
        parts = path.split("/")
        if any(part in {"", ".", ".."} for part in parts):
            raise ValueError(f"invalid original relative path: {path!r}")
        for depth in range(1, len(parts)):
            directory = "/".join(parts[:depth])
            directories.setdefault(
                directory,
                {
                    "key": path_key("d", directory),
                    "kind": "dir",
                    "root": ROOT,
                    "path": directory,
                    "parent": path_key("d", "/".join(parts[: depth - 1])),
                },
            )
        file_key = path_key("f", path)
        observed = row["observer"]
        outcome = "complete"
        if observed["stop"] is not None:
            outcome = "truncated"
        if not row["schedule_agreement"] or not row["metric_parity"]:
            outcome = "unreliable"
        counts[outcome] += 1
        nodes.append(
            {
                "key": file_key,
                "kind": "file",
                "root": ROOT,
                "path": path,
                "parent": path_key("d", "/".join(parts[:-1])),
                "source_sha256": row["sha256"],
                "coverage": [{"producer": PRODUCER, "outcome": outcome}],
            }
        )
        for kind, name, parent, start, end, name_start, name_end, header_end in observed[
            "declarations"
        ]:
            if not 0 <= start <= name_start < name_end < header_end <= end <= row["bytes"]:
                raise ValueError(f"invalid original source range: {path}:{start}")
            nodes.append(
                {
                    "kind": "entity",
                    "key": entity_key(file_key, start),
                    "name": name,
                    "entity_kind": kind,
                    "producer": PRODUCER,
                    "file": file_key,
                    "parent": file_key if parent is None else entity_key(file_key, parent),
                    "span": [start, end],
                    "name_span": [name_start, name_end],
                    "header_end": header_end,
                }
            )
    nodes = [*directories.values(), *nodes]
    return {
        "schema": SCHEMA,
        "inventory": {
            "roots": [{"key": ROOT, "label": "Python declaration receipt"}],
            "revision": receipt_digest,
            "scope": {
                "mode": "diagnostic",
                "source_commit": manifest["source_commit"],
                "unmeasured": ["production_capture", "imports", "references", "resolution"],
            },
            "producers": [{"id": PRODUCER, "version": 1}],
        },
        "nodes": nodes,
        "edges": [],
        "summary": {
            "complete": counts["complete"] == len(files),
            "nodes": len(nodes),
            "edges": 0,
            "coverage": {f"{key}_files": counts[key] for key in COVERAGE_OUTCOMES},
        },
    }


def compare_ownership(graph, receipt):
    """Read the graph's file and parent references back out before comparing with CPython."""
    nodes = {node["key"]: node for node in graph["nodes"]}
    files = {
        node["path"]: node["source_sha256"] for node in nodes.values() if node["kind"] == "file"
    }
    expected_files = {row["path"]: row["sha256"] for row in receipt["files"]}
    if files != expected_files or len(files) != len(receipt["files"]):
        raise ValueError("graph file census or original byte identity differs from the receipt")
    declarations = {}
    for node in nodes.values():
        if node["kind"] == "entity":
            path = nodes[node["file"]]["path"]
            parent = nodes[node["parent"]]
            parent_start = parent["span"][0] if parent["kind"] == "entity" else None
            row = (
                node["entity_kind"],
                node["name"],
                parent_start,
                *node["span"],
                *node["name_span"],
                node["header_end"],
            )
            identity = (row[0], row[1], row[5], row[6])
            per_file = declarations.setdefault(path, {})
            if identity in per_file:
                raise ValueError(f"duplicate declaration identity: {path}:{row[5]}")
            per_file[identity] = row
    counts = Counter()
    differences = []
    for source in receipt["files"]:
        path = source["path"]
        actual = declarations.get(path, {})
        counts["observed"] += len(actual)
        if source["native_declarations"] is None:
            counts["unmeasured_files"] += 1
            counts["unmeasured_observed"] += len(actual)
            continue
        expected = {
            (row[0], row[1], row[5], row[6]): tuple(row) for row in source["native_declarations"]
        }
        common = expected.keys() & actual.keys()
        missing = sorted(expected.keys() - actual.keys())
        extra = sorted(actual.keys() - expected.keys())
        mismatch = sorted(key for key in common if expected[key] != actual[key])
        counts.update(
            native=len(expected),
            exact=len(common) - len(mismatch),
            missing=len(missing),
            extra=len(extra),
            parent_or_span_mismatch=len(mismatch),
        )
        if missing or extra or mismatch:
            differences.append(
                {
                    "path": path,
                    "missing": missing,
                    "extra": extra,
                    "parent_or_span_mismatch": mismatch,
                }
            )
    return dict(counts), differences


def graph_records(graph):
    yield {"record": "header", "schema": graph["schema"], "inventory": graph["inventory"]}
    for node in graph["nodes"]:
        yield {"record": "node", "node": node}
    yield {"record": "summary", "summary": graph["summary"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--receipt", type=Path, required=True)
    parser.add_argument("--output-dir", type=Path, required=True, help="new evidence directory")
    args = parser.parse_args()

    raw = args.receipt.read_bytes()
    receipt_digest = hashlib.sha256(raw).hexdigest()
    receipt = json.loads(raw)
    graph = build_graph(receipt, receipt_digest)
    complete = verify_document(graph)
    counts, differences = compare_ownership(graph, receipt)
    args.output_dir.mkdir(parents=True, exist_ok=False)
    document = args.output_dir / "graph.json"
    stream = args.output_dir / "graph.jsonl"
    write_text_atomic(document, json.dumps(graph, indent=2) + "\n", encoding="utf-8", newline="\n")
    with open_atomic(stream, encoding="utf-8", newline="\n") as output:
        for record in graph_records(graph):
            output.write(json.dumps(record) + "\n")
    with stream.open(encoding="utf-8") as source:
        if verify_json_lines(source) != complete:
            raise ValueError("JSON and JSONL coverage differs")
    report = {
        "receipt_sha256": receipt_digest,
        "source_manifest": receipt["manifest"],
        "mode": "diagnostic Python declaration ownership, no producer edges or shared capture",
        "source_complete": complete,
        "files": len(receipt["files"]),
        "nodes": len(graph["nodes"]),
        "ownership": counts,
        "differences": differences,
    }
    write_text_atomic(
        args.output_dir / "report.json",
        json.dumps(report, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )
    print(
        json.dumps({key: value for key, value in report.items() if key != "differences"}, indent=2)
    )
    return int(any(counts.get(key) for key in ("extra", "parent_or_span_mismatch")))


if __name__ == "__main__":
    raise SystemExit(main())

"""Check complete private Python graph streams against pinned CPython facts."""

from __future__ import annotations

import argparse
import ast
import json
import sys
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_python_corpus import KINDS
from graph_verify import SCHEMA, verify_document, verify_json_lines
from qualify_captured_python_authored_base_targets import expected_targets, projection_summary
from qualify_captured_python_module_cycles import project_cycles
from qualify_captured_python_module_inventory import (
    COHORTS,
    canonical,
    digest,
    expected_sources,
    file_key,
    git_manifest,
    strict_json,
    verify_capture,
    write_text_atomic,
)
from qualify_retained_python_graph import display_path, expected_graph, path_key

PRODUCER = "ruff-python-parser-0.0.23/py312/import-dependency-facts"
RAW_BASE_OUTCOMES = {
    "outside_scope",
    "opaque_module_binding",
    "multiple_writes",
    "no_prior_import",
}
CHECKED_FAILURES = {
    "namespace",
    "external",
    "missing_local",
    "not_package",
    "unsupported",
    "unqualified_importer",
    "self_import",
    "unavailable_source",
    "unqualified_target_identity",
    "no_unique_source_class",
}
HEADER = {
    "record": "header",
    "schema": SCHEMA,
    "inventory": {
        "roots": [{"key": "r0", "label": "python-corpus"}],
        "revision": "retained-class-proof",
        "scope": {"selection": "python-file-owned-classes-and-bases"},
        "producers": [{"id": PRODUCER, "version": 1}],
    },
}


def expected_baseline(capture_root, manifest):
    """Use the existing CPython class graph witness, including the metadata-only files."""
    import_root = PurePosixPath(manifest["import_root"])
    files = []
    for entry in manifest["entries"]:
        path = import_root / entry["path"]
        if entry["kind"] == "file" and path.suffix == ".py":
            source = (capture_root / path).read_bytes()
            files.append(
                {
                    "file_key": file_key(path),
                    "path": path.as_posix(),
                    "sha256": entry["original_sha256"],
                    "cpython_declarations": sum(
                        type(node) in KINDS
                        for node in ast.walk(ast.parse(source, filename=path.as_posix()))
                    ),
                }
            )
    nodes, edges, classes = expected_graph(files, capture_root, PRODUCER)

    # The manifest paths are relative to the import root. The graph inventory is
    # relative to the capture root, so ancestors and report-only files also occur.
    for entry in manifest["entries"]:
        path = import_root / entry["path"]
        kind = entry["kind"]
        if kind not in {"directory", "file"}:
            raise ValueError(f"unsupported graph inventory entry: {path} ({kind})")
        parent = path if kind == "directory" else path.parent
        for directory in (parent, *parent.parents):
            key = path_key("d", directory)
            nodes.setdefault(
                key,
                {
                    "key": key,
                    "kind": "dir",
                    "root": "r0",
                    "path": display_path(directory),
                    "parent": path_key("d", directory.parent) if directory.parts else None,
                },
            )
        if kind == "file":
            key = file_key(path)
            nodes.setdefault(
                key,
                {
                    "key": key,
                    "kind": "file",
                    "root": "r0",
                    "path": display_path(path),
                    "parent": path_key("d", path.parent),
                },
            )
    return nodes, edges, classes, len(files)


def with_authored_links(nodes, edges, projection):
    """Apply CPython-checked outcomes to their exact source occurrences."""
    linked = dict(edges)
    links = []
    for row in projection["files"]:
        path = PurePosixPath(row["file"])
        source_file_key = file_key(path)
        for base in row["bases"]:
            outcome = base["outcome"]
            if outcome in RAW_BASE_OUTCOMES and "target" not in base:
                continue
            if "target" not in base:
                raise ValueError(f"{path}: checked base lacks a target decision")
            owner = base["class_start"]
            start, end = base["span"]
            ordinal = base["base_ordinal"]
            origin = f"e:{source_file_key}:{owner}"
            key = (origin, ordinal)
            edge = linked.get(key)
            if (
                edge is None
                or edge["binding_outcome"] != "no_prior_class"
                or (edge["start"], edge["end"]) != (start, end)
                or origin not in nodes
            ):
                raise ValueError(f"{key}: authored check lacks a matching graph edge")
            target = base["target"]
            if outcome in CHECKED_FAILURES and target is None:
                linked[key] = edge | {
                    "binding_outcome": outcome,
                    "runtime_availability": "unassessed",
                }
                continue
            if outcome != "linked" or target is None:
                raise ValueError(f"{key}: invalid authored graph outcome")
            target_file_key = target["file_key"]
            destination = f"e:{target_file_key}:{target['class_start']}"
            if (
                target_file_key == source_file_key
                or target_file_key != file_key(PurePosixPath(target["file"]))
                or destination not in nodes
            ):
                raise ValueError(f"{key}: authored target lacks a matching graph endpoint")
            linked[key] = edge | {
                "binding_outcome": "authored_imported_class",
                "resolution": "resolved",
                "runtime_availability": "unassessed",
                "to": destination,
            }
            links.append(
                {
                    "source_file_key": source_file_key,
                    "source_class_start": owner,
                    "base_ordinal": ordinal,
                    "base_span": [start, end],
                    "target_file_key": target_file_key,
                    "target_class_start": target["class_start"],
                }
            )
    return linked, links


def qualify_document(header, nodes, edges, summary):
    """Validate a canonical document built from previously qualified stream records."""
    document = {
        "schema": header["schema"],
        "inventory": header["inventory"],
        "nodes": nodes,
        "edges": edges,
        "summary": summary["summary"],
    }
    encoded = canonical(document)
    if not verify_document(strict_json(encoded)):
        raise ValueError("projected graph document claims partial coverage")
    return digest(encoded.encode("ascii"))


def qualify_stream(raw, nodes, edges):
    """Require exact ordered records and verify the corresponding document."""
    if not raw.endswith(b"\n"):
        raise ValueError("graph must end with a complete newline")
    lines = raw[:-1].decode("utf-8", errors="strict").split("\n")
    if not verify_json_lines(lines):
        raise ValueError("graph claims partial coverage")
    header = strict_json(lines[0])
    if canonical(header) != canonical(HEADER):
        raise ValueError("graph header differs from the retained capture scope")
    summary = {
        "record": "summary",
        "summary": {
            "nodes": len(nodes),
            "edges": len(edges),
            "complete": True,
            "coverage": dict.fromkeys(
                (
                    "unread_files",
                    "unsupported_files",
                    "truncated_files",
                    "capped_files",
                    "unreliable_files",
                ),
                0,
            ),
        },
    }
    actual_summary = strict_json(lines[-1])
    if canonical(actual_summary) != canonical(summary):
        raise ValueError("graph summary differs from the complete original-byte inventory")
    remaining = {"node": dict(nodes), "edge": dict(edges)}
    accepted = {"node": [], "edge": []}
    order = []
    for line in lines[1:-1]:
        record = strict_json(line)
        kind = record["record"]
        row = record[kind]
        key = row["key"] if kind == "node" else (row["from"], row.get("base_ordinal"))
        expected = remaining[kind].pop(key, None)
        if canonical(record) != canonical({"record": kind, kind: expected}):
            raise ValueError(f"{key}: graph {kind} differs from the original-byte projection")
        order.append((kind, key))
        accepted[kind].append(row)
    if any(remaining.values()):
        raise ValueError("graph omitted original nodes or base edges")
    document_sha256 = qualify_document(
        header, accepted["node"], accepted["edge"], actual_summary
    )
    return order, document_sha256


def qualify_pair(capture_root, manifest, projection, baseline, graph):
    nodes, edges, classes, files = expected_baseline(capture_root, manifest)
    linked, links = with_authored_links(nodes, edges, projection)
    baseline_order, baseline_document = qualify_stream(baseline, nodes, edges)
    graph_order, graph_document = qualify_stream(graph, nodes, linked)
    if baseline_order != graph_order:
        raise ValueError("linked and unlinked graphs differ in record order")
    return {
        "summary": {
            "files": files,
            "metadata_entries": len(manifest["entries"]),
            "classes": classes,
            "nodes": len(nodes),
            "edges": len(edges),
            "resolved_edges": sum("to" in edge for edge in linked.values()),
            "cross_file_edges": len(links),
        },
        "links": links,
        "document_projection": {
            "schema": SCHEMA,
            "serialization": "compact ASCII JSON with sorted object keys and no trailing newline",
            "baseline_sha256": baseline_document,
            "graph_sha256": graph_document,
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cohort", choices=COHORTS, required=True)
    for name in ("repo", "capture-root", "manifest", "authored", "baseline", "graph", "output"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    if not __debug__ or sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        parser.error("qualification requires CPython 3.12.13 without optimization")
    if args.output.resolve() in {
        path.resolve() for path in (args.manifest, args.authored, args.baseline, args.graph)
    }:
        parser.error("qualification output must differ from its inputs")

    manifest_bytes = args.manifest.read_bytes()
    pin = COHORTS[args.cohort]
    manifest, _ = git_manifest(args.repo, pin)
    if canonical(strict_json(manifest_bytes)) != canonical(manifest):
        raise ValueError("staging manifest differs from independently pinned Git originals")
    authored = args.authored.read_bytes()
    receipt = strict_json(authored)
    binding = {
        "schema": "fdu-captured-python-authored-base-target-qualification/1",
        "cohort": args.cohort,
        "commit": manifest["commit"],
        "leaf_manifest_sha256": manifest["leaf_manifest_sha256"],
        "capture_manifest_sha256": digest(manifest_bytes),
        "native_exact": True,
    }
    if canonical({key: receipt.get(key) for key in binding}) != canonical(binding):
        raise ValueError("authored-base receipt does not qualify this exact capture manifest")

    sources = expected_sources(args.capture_root, manifest, module_prerequisites=True)
    module_graph = project_cycles(sources)
    projection = expected_targets(args.capture_root, manifest, sources, module_graph)
    summary = projection_summary(projection)
    if summary["files"] != pin["source_files"] or any(
        canonical(receipt.get(key)) != canonical(expected)
        for key, expected in (
            ("summary", summary),
            ("authored_base_targets", projection),
            ("graph", module_graph),
        )
    ):
        raise ValueError("authored-base receipt differs from the pinned CPython projection")

    baseline = args.baseline.read_bytes()
    graph = args.graph.read_bytes()
    result = qualify_pair(args.capture_root, manifest, projection, baseline, graph)
    verify_capture(args.capture_root, manifest)
    report = {
        "schema": "fdu-captured-python-cross-file-graph-qualification/1",
        "cohort": args.cohort,
        "commit": manifest["commit"],
        "capture_manifest_sha256": digest(manifest_bytes),
        "authored_qualification_sha256": digest(authored),
        "baseline_sha256": digest(baseline),
        "graph_sha256": digest(graph),
        "exact": True,
        "runtime_availability": "unassessed",
        **result,
    }
    write_text_atomic(args.output, json.dumps(report, indent=2) + "\n")
    print(canonical({"exact": True, **result["summary"]}))


if __name__ == "__main__":
    main()

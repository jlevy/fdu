"""Prototype cross-record verifier for the draft fdu.graph/1 JSON and JSON Lines exports.

Run softschema for structural validation of the document or each stream record.
The verifier returns the summary's coverage completeness for a valid export.
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import defaultdict
from collections.abc import Iterable
from dataclasses import dataclass
from pathlib import Path
from typing import Any, NoReturn, TextIO

SCHEMA = "fdu.graph/1"
PARTIAL_OUTCOMES = ("unread", "truncated", "capped", "unreliable")
COVERAGE_OUTCOMES = (*PARTIAL_OUTCOMES, "unsupported")
PYTHON_PROJECTION = "retained-directories-and-regular-files-with-python-declarations"
PYTHON_UNIT = "python-declarations"


class GraphError(ValueError):
    """The graph violates a framing or cross-record invariant."""


@dataclass(slots=True)
class NodeInfo:
    kind: str
    root_or_file: str
    parent: str | None
    parent_chain_checked: bool = False


def unique_keys(rows: Iterable[dict[str, Any]], field: str, label: str) -> set[str]:
    keys: set[str] = set()
    for row in rows:
        key = row[field]
        if key in keys:
            raise GraphError(f"duplicate {label} {key!r}")
        keys.add(key)
    return keys


class PythonGraphFacts:
    """Check cross-record evidence specific to the prepared Python projection."""

    def __init__(self, inventory: dict[str, Any]):
        scope, roots, producers = (
            inventory["scope"],
            inventory["roots"],
            inventory["producers"],
        )
        if inventory.get("snapshot") != inventory["revision"] or scope.get(
            "roots"
        ) != len(roots):
            raise GraphError("Python capture identity or root count differs")
        if (
            len(producers) != 1
            or scope.get("analyze") != [PYTHON_UNIT]
            or scope.get("links") != []
        ):
            raise GraphError(
                "Python projection needs one declared producer and declaration unit"
            )
        self.producer = producers[0]["id"]
        self.limits = scope["admission_limits"]
        self.files: dict[str, tuple[str, int]] = {}
        self.entities: dict[str, list[dict[str, Any]]] = defaultdict(list)
        self.inventory_complete = all(root["status"]["complete"] for root in roots)
        self.controls_complete = all(
            root["ignore_rules"] is None or root["ignore_rules"]["refused"] == 0
            for root in roots
        )

    def add_node(self, node: dict[str, Any]) -> None:
        match node["kind"]:
            case "dir":
                if "attrs" not in node:
                    raise GraphError(
                        f"directory {node['key']!r} needs captured attributes"
                    )
            case "entity":
                self.entities[node["file"]].append(node)
            case "file":
                coverage = node.get("coverage", [])
                if (
                    len(coverage) != 1
                    or coverage[0].get("unit") != PYTHON_UNIT
                    or coverage[0].get("producer") != self.producer
                ):
                    raise GraphError(
                        f"file {node['key']!r} needs one Python unit outcome"
                    )
                outcome = coverage[0]["outcome"]
                if outcome not in (
                    "complete",
                    "inapplicable",
                    "unread",
                    "unsupported",
                    "capped",
                    "unreliable",
                ):
                    raise GraphError(f"invalid Python file outcome {outcome!r}")
                size = node["attrs"]["size"]
                if type(size) is not int or size < 0:
                    raise GraphError(f"invalid captured size for file {node['key']!r}")
                self.files[node["key"]] = (outcome, size)
            case _:
                raise GraphError(f"invalid Python graph node kind {node['kind']!r}")

    def check_entities(self) -> int:
        count = 0
        for file, rows in self.entities.items():
            outcome, size = self.files[file]
            if outcome != "complete" or len(rows) > self.limits["declarations"]:
                raise GraphError(
                    f"file {file!r} cannot publish these Python declarations"
                )
            enclosing: list[dict[str, Any]] = []
            previous = -1
            for row in rows:
                start, end = row["start"], row["end"]
                if (
                    any(
                        type(row[field]) is not int
                        for field in (
                            "start",
                            "end",
                            "name_start",
                            "name_end",
                            "header_end",
                        )
                    )
                    or not previous
                    < start
                    < row["name_start"]
                    < row["name_end"]
                    < row["header_end"]
                    <= end
                    <= size
                    or row["key"] != f"e:{file}:{start}"
                ):
                    raise GraphError(
                        f"invalid Python declaration range or key at {row['key']!r}"
                    )
                previous = start
                while enclosing and enclosing[-1]["end"] <= start:
                    enclosing.pop()
                parent = enclosing[-1] if enclosing else None
                if row["parent"] != (parent["key"] if parent else file) or (
                    parent is not None and end > parent["end"]
                ):
                    raise GraphError(f"invalid Python lexical owner at {row['key']!r}")
                kind = row["entity_kind"]
                if kind == "class":
                    if row["async"] is not False:
                        raise GraphError(
                            f"Python class cannot be async at {row['key']!r}"
                        )
                else:
                    method = parent is not None and parent["entity_kind"] == "class"
                    expected = "function"
                    if method:
                        expected = (
                            "constructor" if row["name"] == "__init__" else "method"
                        )
                    if kind != expected or not isinstance(row["async"], bool):
                        raise GraphError(
                            f"invalid Python declaration kind at {row['key']!r}"
                        )
                enclosing.append(row)
            count += len(rows)
        return count

    def check_summary(self, summary: dict[str, Any]) -> None:
        coverage = summary["coverage"]
        units = coverage.get("units", [])
        if len(units) != 1 or coverage.get("links") != []:
            raise GraphError("summary needs one Python declaration unit and no links")
        declarations = self.check_entities()
        accepted = [
            size for outcome, size in self.files.values() if outcome == "complete"
        ]
        inapplicable = sum(
            outcome == "inapplicable" for outcome, _ in self.files.values()
        )
        refused = len(self.files) - len(accepted) - inapplicable
        expected_outcomes = {
            "unit": PYTHON_UNIT,
            "producer": self.producer,
            "complete": refused == 0,
            "files": len(self.files),
            "prepared": len(accepted),
            "inapplicable": inapplicable,
            "refused": refused,
            "declarations": declarations,
        }
        if any(
            type(units[0].get(field)) is not type(value) or units[0][field] != value
            for field, value in expected_outcomes.items()
        ):
            raise GraphError(
                "Python unit outcomes differ from its file and declaration records"
            )
        unseen = coverage["unseen_files"]
        expected_unseen = 0 if self.inventory_complete else None
        if (
            coverage.get("inventory_complete") is not self.inventory_complete
            or coverage.get("controls_complete") is not self.controls_complete
            or type(unseen) is not type(expected_unseen)
            or unseen != expected_unseen
            or summary["complete"]
            is not (self.inventory_complete and self.controls_complete and refused == 0)
        ):
            raise GraphError(
                "Python summary completeness differs from captured evidence"
            )
        source_bytes = sum(accepted)
        admitted_bytes = units[0]["admitted_bytes"]
        bytes_read = units[0]["bytes_read"]
        if (
            type(admitted_bytes) is not int
            or type(bytes_read) is not int
            or len(accepted) > self.limits["retained_files"]
            or max(accepted, default=0) > self.limits["source_bytes"]
            or declarations > self.limits["retained_declarations"]
            or not source_bytes <= admitted_bytes <= self.limits["retained_bytes"]
            or not source_bytes
            <= bytes_read
            <= sum(
                size + 1
                for outcome, size in self.files.values()
                if outcome != "inapplicable"
            )
        ):
            raise GraphError(
                "Python source totals exceed the admitted inputs or limits"
            )


class GraphVerifier:
    def __init__(self, schema: str, inventory: dict[str, Any]):
        if schema != SCHEMA:
            raise GraphError(f"expected schema {SCHEMA!r}, got {schema!r}")
        self.roots = dict.fromkeys(
            unique_keys(inventory["roots"], "key", "root key"), False
        )
        self.producers = unique_keys(inventory["producers"], "id", "producer id")
        self.nodes: dict[str, NodeInfo] = {}
        self.edge_count = 0
        self.budget_exhausted = False
        self.coverage_counts: dict[str, int] = dict.fromkeys(COVERAGE_OUTCOMES, 0)
        self.python = (
            PythonGraphFacts(inventory)
            if inventory["scope"].get("projection") == PYTHON_PROJECTION
            else None
        )

    def check_producer(self, producer: str, subject: str) -> None:
        if producer not in self.producers:
            raise GraphError(f"{subject} names unknown producer {producer!r}")

    def add_node(self, node: dict[str, Any]) -> None:
        key, kind, parent = node["key"], node["kind"], node["parent"]
        if key in self.nodes:
            raise GraphError(f"duplicate node key {key!r}")
        if self.python is not None:
            self.python.add_node(node)
        if kind == "entity":
            self.check_producer(node["producer"], f"node {key!r}")
            self.nodes[key] = NodeInfo(kind, node["file"], parent)
            return

        root = node["root"]
        if root not in self.roots:
            raise GraphError(f"node {key!r} names unknown root {root!r}")
        if (node["path"] == "") != (parent is None):
            raise GraphError(
                f"node {key!r}: only a root node has an empty path and null parent"
            )
        if parent is None:
            if kind != "dir":
                raise GraphError(f"root node {key!r} must be a directory")
            if self.roots[root]:
                raise GraphError(f"multiple root nodes for {root!r}")
            self.roots[root] = True

        outcomes: set[str] = set()
        coverage_subject = f"coverage on node {key!r}"
        for entry in node.get("coverage", []):
            if entry["producer"] is not None:
                self.check_producer(entry["producer"], coverage_subject)
            outcomes.add(entry["outcome"])
        if kind == "file":
            for outcome in outcomes.intersection(self.coverage_counts):
                self.coverage_counts[outcome] += 1
        self.nodes[key] = NodeInfo(kind, root, parent)

    def check_nodes(self) -> None:
        for root, present in self.roots.items():
            if not present:
                raise GraphError(f"missing root node for {root!r}")

        # Node order within the node phase can put children before parents. Mark each
        # checked chain so deep forests take linear time without recursive calls.
        for key in self.nodes:
            current: str | None = key
            pending: set[str] = set()
            while current is not None and not self.nodes[current].parent_chain_checked:
                if current in pending:
                    raise GraphError(f"parent cycle at node {current!r}")
                pending.add(current)
                node = self.nodes[current]
                self.check_parent(current, node)
                current = node.parent
            for checked in pending:
                self.nodes[checked].parent_chain_checked = True

    def check_parent(self, key: str, node: NodeInfo) -> None:
        if node.kind == "entity":
            owning_file = self.nodes.get(node.root_or_file)
            if owning_file is None:
                raise GraphError(
                    f"node {key!r} names unknown file {node.root_or_file!r}"
                )
            if owning_file.kind != "file":
                raise GraphError(
                    f"node {key!r} names a non-file node as its owning file"
                )
        elif node.parent is None:
            return

        parent = self.nodes.get(node.parent) if node.parent is not None else None
        if parent is None:
            raise GraphError(f"node {key!r} names unknown parent {node.parent!r}")
        if node.kind == "entity":
            if parent.kind not in ("file", "entity"):
                raise GraphError(f"entity {key!r} needs a file or entity parent")
            parent_file = node.parent if parent.kind == "file" else parent.root_or_file
            if parent_file != node.root_or_file:
                raise GraphError(
                    f"entity {key!r} and its parent must belong to the same file"
                )
        else:
            if parent.kind != "dir":
                raise GraphError(f"node {key!r} needs a directory parent")
            if parent.root_or_file != node.root_or_file:
                raise GraphError(
                    f"node {key!r} and its parent must belong to the same root"
                )

    def add_edge(self, edge: dict[str, Any]) -> None:
        if self.python is not None:
            raise GraphError(
                "the prepared Python projection does not declare relationship edges"
            )
        source = edge["from"]
        resolution = edge["resolution"]
        omitted = edge.get("target_omitted") is True
        subject = f"edge {self.edge_count + 1} from {source!r}"
        self.check_producer(edge["producer"], subject)
        if source not in self.nodes:
            raise GraphError(f"{subject} names an unknown source")
        if resolution == "resolved":
            target = edge.get("to")
            if not target:
                raise GraphError(f"{subject}: resolved edge requires a target key")
            if target in self.nodes and omitted:
                raise GraphError(
                    f"{subject}: target_omitted is true for a present target {target!r}"
                )
            if target not in self.nodes and not omitted:
                raise GraphError(f"{subject} names unknown target {target!r}")
        elif omitted or "to" in edge:
            raise GraphError(
                f"{subject}: to and target_omitted apply only to resolved edges"
            )
        self.budget_exhausted |= resolution == "budget_exhausted"
        self.edge_count += 1

    def check_summary(self, summary: dict[str, Any]) -> bool:
        counts = {"nodes": len(self.nodes), "edges": self.edge_count}
        coverage = {
            f"{outcome}_files": count for outcome, count in self.coverage_counts.items()
        }
        for reported, expected in ((summary, counts), (summary["coverage"], coverage)):
            for field, count in expected.items():
                value = reported.get(field)
                if isinstance(value, bool) or value != count:
                    raise GraphError(
                        f"summary {field}: expected {count}, got {value!r}"
                    )
        complete = summary["complete"]
        if not isinstance(complete, bool):
            raise GraphError("summary complete must be a boolean")
        if complete and (
            self.budget_exhausted
            or any(self.coverage_counts[outcome] for outcome in PARTIAL_OUTCOMES)
        ):
            raise GraphError("summary claims complete coverage despite partial results")
        if self.python is not None:
            self.python.check_summary(summary)
        return complete


def verify_document(document: dict[str, Any]) -> bool:
    """Check a decoded document and return its reported coverage completeness."""
    if "record" in document:
        raise GraphError("expected a graph document")
    verifier = GraphVerifier(document["schema"], document["inventory"])
    for node in document["nodes"]:
        verifier.add_node(node)
    verifier.check_nodes()
    for edge in document["edges"]:
        verifier.add_edge(edge)
    return verifier.check_summary(document["summary"])


def reject_json_constant(token: str) -> NoReturn:
    raise GraphError(f"invalid JSON constant {token}")


def verify_json_lines(lines: Iterable[str]) -> bool:
    """Check a stream through EOF and return its reported coverage completeness."""
    verifier: GraphVerifier | None = None
    complete: bool | None = None
    for number, line in enumerate(lines, start=1):
        try:
            if complete is not None:
                raise GraphError("record after terminal summary")
            record = json.loads(line, parse_constant=reject_json_constant)
            kind = record.get("record")
            if verifier is None:
                if kind != "header":
                    raise GraphError("expected header as the first record")
                verifier = GraphVerifier(record["schema"], record["inventory"])
            elif kind == "header":
                raise GraphError("duplicate header")
            elif kind == "node":
                if verifier.edge_count:
                    raise GraphError("node after edge")
                verifier.add_node(record["node"])
            elif kind == "edge":
                if not verifier.edge_count:
                    verifier.check_nodes()
                verifier.add_edge(record["edge"])
            elif kind == "summary":
                if not verifier.edge_count:
                    verifier.check_nodes()
                complete = verifier.check_summary(record["summary"])
            else:
                raise GraphError(f"unknown record kind {kind!r}")
        except json.JSONDecodeError as error:
            raise GraphError(f"line {number}: invalid JSON: {error.msg}") from error
        except (GraphError, AttributeError, KeyError, TypeError) as error:
            raise GraphError(f"line {number}: {error}") from error

    if verifier is None:
        raise GraphError("missing header")
    if complete is None:
        raise GraphError("missing terminal summary")
    return complete


def verify_input(source: TextIO, format_name: str) -> bool:
    if format_name == "jsonl":
        return verify_json_lines(source)
    return verify_document(json.load(source, parse_constant=reject_json_constant))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("format", choices=("json", "jsonl"))
    parser.add_argument(
        "path", nargs="?", default="-", help="read stdin with - or no path"
    )
    args = parser.parse_args()
    try:
        if args.path == "-":
            complete = verify_input(sys.stdin, args.format)
        else:
            with Path(args.path).open(encoding="utf-8") as source:
                complete = verify_input(source, args.format)
    except (OSError, ValueError, AttributeError, KeyError, TypeError) as error:
        print(f"invalid {SCHEMA} export: {error}", file=sys.stderr)
        return 1
    print(
        f"valid {SCHEMA} export with {'complete' if complete else 'partial'} coverage"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())

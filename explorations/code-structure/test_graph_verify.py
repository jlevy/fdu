"""Exercise the same graph invariants through document and stream framing."""

from __future__ import annotations

import json
import unittest
from collections.abc import Iterator
from typing import Any

from graph_verify import GraphError, verify_document, verify_json_lines


def example() -> dict[str, Any]:
    return {
        "schema": "fdu.graph/1",
        "inventory": {
            "roots": [
                {"key": "demo", "label": "Demo"},
                {"key": "other", "label": "Other"},
            ],
            "revision": "demo-1",
            "scope": {},
            "producers": [
                {"id": "typescript", "version": 1},
                {"id": "other", "version": 2},
            ],
        },
        "nodes": [
            {"key": "demo:", "kind": "dir", "root": "demo", "path": "", "parent": None},
            {
                "key": "other:",
                "kind": "dir",
                "root": "other",
                "path": "",
                "parent": None,
            },
            {
                "key": "demo:api.ts",
                "kind": "file",
                "root": "demo",
                "path": "api.ts",
                "parent": "demo:",
                "coverage": [{"producer": "typescript", "outcome": "complete"}],
            },
            {
                "key": "demo:api.ts:read",
                "kind": "entity",
                "file": "demo:api.ts",
                "parent": "demo:api.ts",
                "entity_kind": "function",
                "name": "read",
                "producer": "typescript",
            },
            {
                "key": "other:notes.txt",
                "kind": "file",
                "root": "other",
                "path": "notes.txt",
                "parent": "other:",
                "coverage": [{"producer": None, "outcome": "unsupported"}],
            },
        ],
        "edges": [
            {
                "from": "demo:api.ts",
                "to": "demo:api.ts:read",
                "kind": "uses",
                "text": "read",
                "resolution": "resolved",
                "producer": "typescript",
            },
            {
                "from": "demo:api.ts",
                "to": "demo:omitted.ts",
                "kind": "imports",
                "text": "./omitted",
                "resolution": "resolved",
                "target_omitted": True,
                "producer": "typescript",
            },
            {
                "from": "demo:api.ts",
                "kind": "imports",
                "text": "node:fs",
                "resolution": "external",
                "producer": "typescript",
            },
        ],
        "summary": {
            "complete": True,
            "nodes": 5,
            "edges": 3,
            "coverage": {
                "unread_files": 0,
                "unsupported_files": 1,
                "truncated_files": 0,
                "capped_files": 0,
                "unreliable_files": 0,
            },
        },
    }


def records(graph: dict[str, Any]) -> Iterator[str]:
    yield json.dumps(
        {"record": "header", "schema": graph["schema"], "inventory": graph["inventory"]}
    )
    for node in graph["nodes"]:
        yield json.dumps({"record": "node", "node": node})
    for edge in graph["edges"]:
        yield json.dumps({"record": "edge", "edge": edge})
    yield json.dumps({"record": "summary", "summary": graph["summary"]})


def python_example() -> dict[str, Any]:
    graph = example()
    inventory = graph["inventory"]
    inventory["roots"] = [
        {**inventory["roots"][0], "status": {"complete": True}, "ignore_rules": None}
    ]
    inventory["snapshot"] = inventory["revision"]
    inventory["scope"] = {
        "projection": "retained-directories-and-regular-files-with-python-declarations",
        "roots": 1,
        "analyze": ["python-declarations"],
        "links": [],
        "admission_limits": {
            "source_bytes": 128,
            "declarations": 6,
            "retained_files": 2,
            "retained_bytes": 500,
            "retained_declarations": 10,
        },
    }
    inventory["producers"] = [{"id": "python", "version": 1}]
    file = "demo:source.py"
    root = graph["nodes"][0]
    root["attrs"] = {"size": 0}
    graph["nodes"] = [
        root,
        {
            "key": file,
            "kind": "file",
            "root": "demo",
            "path": "source.py",
            "parent": root["key"],
            "attrs": {"size": 96},
            "coverage": [
                {
                    "unit": "python-declarations",
                    "producer": "python",
                    "outcome": "complete",
                }
            ],
        },
    ]
    for start, end, parent, kind, name in [
        (0, 96, file, "class", "C"),
        (16, 81, f"e:{file}:0", "method", "m"),
        (34, 64, f"e:{file}:16", "function", "inner"),
    ]:
        graph["nodes"].append(
            {
                "key": f"e:{file}:{start}",
                "kind": "entity",
                "file": file,
                "parent": parent,
                "producer": "python",
                "entity_kind": kind,
                "name": name,
                "async": False,
                "start": start,
                "end": end,
                "name_start": start + 6,
                "name_end": start + 6 + len(name),
                "header_end": start + 15,
            }
        )
    graph["edges"].clear()
    graph["summary"].update(nodes=5, edges=0)
    graph["summary"]["coverage"].update(
        unsupported_files=0,
        inventory_complete=True,
        controls_complete=True,
        unseen_files=0,
        links=[],
        units=[
            {
                "unit": "python-declarations",
                "producer": "python",
                "complete": True,
                "files": 1,
                "prepared": 1,
                "inapplicable": 0,
                "refused": 0,
                "declarations": 3,
                "bytes_read": 96,
                "admitted_bytes": 200,
            }
        ],
    )
    return graph


class GraphVerifyTest(unittest.TestCase):
    def assert_rejected(self, graph: dict[str, Any], error: str) -> None:
        with self.assertRaisesRegex(GraphError, error):
            verify_document(graph)
        with self.assertRaisesRegex(GraphError, error):
            verify_json_lines(records(graph))

    def test_valid_export_allows_forward_parents_and_selected_out_targets(self) -> None:
        graph = example()
        graph["nodes"].reverse()
        self.assertTrue(verify_document(graph))
        self.assertTrue(verify_json_lines(records(graph)))

    def test_complete_transport_can_describe_partial_coverage(self) -> None:
        graph = example()
        graph["nodes"][2]["coverage"] = [
            {"producer": "typescript", "outcome": "capped"},
            {"producer": "other", "outcome": "capped"},
            {"producer": "typescript", "outcome": "truncated"},
        ]
        graph["summary"]["coverage"].update(capped_files=1, truncated_files=1)
        self.assert_rejected(graph, "complete.*partial")
        graph["summary"]["complete"] = False
        self.assertFalse(verify_document(graph))
        self.assertFalse(verify_json_lines(records(graph)))

    def test_complete_transport_can_report_other_missing_data(self) -> None:
        graph = example()
        graph["summary"]["complete"] = False
        self.assertFalse(verify_document(graph))
        self.assertFalse(verify_json_lines(records(graph)))

    def test_export_can_have_no_edges(self) -> None:
        graph = example()
        graph["edges"].clear()
        graph["summary"]["edges"] = 0
        self.assertTrue(verify_document(graph))
        self.assertTrue(verify_json_lines(records(graph)))

    def test_prepared_python_exports_check_scope_and_file_evidence(self) -> None:
        graph = python_example()
        self.assertTrue(verify_document(graph))
        self.assertTrue(verify_json_lines(records(graph)))
        for field, value, error in (
            ("parent", "e:demo:source.py:0", "lexical owner"),
            ("end", 82, "lexical owner"),
            ("end", 97, "declaration range"),
            ("entity_kind", "method", "declaration kind"),
            ("key", "new", "declaration range"),
            ("name", "", "declaration name"),
        ):
            with self.subTest(field=field, value=value):
                graph = python_example()
                graph["nodes"][-1][field] = value
                self.assert_rejected(graph, error)
        graph = python_example()
        graph["nodes"][1]["coverage"].clear()
        self.assert_rejected(graph, "one Python unit outcome")
        graph = python_example()
        graph["summary"]["coverage"]["units"][0]["prepared"] = 0
        self.assert_rejected(graph, "Python unit outcomes")
        graph = python_example()
        graph["summary"]["coverage"]["units"][0]["bytes_read"] = 95
        self.assert_rejected(graph, "Python source totals")
        graph = python_example()
        graph["summary"]["complete"] = False
        self.assert_rejected(graph, "Python summary completeness")

    def test_duplicate_keys(self) -> None:
        for holder, field, error in (
            ("inventory", "roots", "duplicate root key"),
            ("inventory", "producers", "duplicate producer id"),
            (None, "nodes", "duplicate node key"),
        ):
            with self.subTest(field=field):
                graph = example()
                rows = graph[holder][field] if holder else graph[field]
                rows.append(rows[0].copy())
                self.assert_rejected(graph, error)

    def test_unknown_references(self) -> None:
        for row, index, field, error in (
            ("nodes", 2, "root", "unknown root"),
            ("nodes", 2, "parent", "unknown parent"),
            ("nodes", 3, "file", "unknown file"),
            ("nodes", 3, "producer", "unknown producer"),
            ("edges", 0, "from", "unknown source"),
            ("edges", 0, "to", "unknown target"),
            ("edges", 0, "producer", "unknown producer"),
        ):
            with self.subTest(row=row, field=field):
                graph = example()
                graph[row][index][field] = "missing"
                self.assert_rejected(graph, error)
        graph = example()
        graph["nodes"][2]["coverage"][0]["producer"] = "missing"
        self.assert_rejected(graph, "unknown producer")

    def test_invalid_containment(self) -> None:
        for index, field, value, error in (
            (0, "path", "src", "empty path"),
            (0, "kind", "file", "root node .* must be a directory"),
            (2, "parent", "other:", "same root"),
            (2, "parent", "other:notes.txt", "directory parent"),
            (3, "file", "demo:", "owning file"),
            (3, "parent", "demo:", "file or entity parent"),
            (3, "parent", "other:notes.txt", "same file"),
            (3, "parent", "demo:api.ts:read", "parent cycle"),
        ):
            with self.subTest(index=index, field=field, value=value):
                graph = example()
                graph["nodes"][index][field] = value
                self.assert_rejected(graph, error)

    def test_each_inventory_root_has_one_anchor(self) -> None:
        graph = example()
        graph["nodes"].append({**graph["nodes"][0], "key": "duplicate-anchor"})
        self.assert_rejected(graph, "multiple root nodes")

        graph = example()
        graph["inventory"]["roots"].append({"key": "empty", "label": "Empty"})
        self.assert_rejected(graph, "missing root node")

    def test_omission_marker_is_only_for_absent_resolved_targets(self) -> None:
        graph = example()
        graph["edges"][1]["target_omitted"] = False
        self.assert_rejected(graph, "unknown target")

        graph = example()
        graph["edges"][0]["target_omitted"] = True
        self.assert_rejected(graph, "target_omitted.*present")

        graph = example()
        graph["edges"][2]["target_omitted"] = True
        self.assert_rejected(graph, "target_omitted.*resolved")

        graph = example()
        del graph["edges"][1]["to"]
        self.assert_rejected(graph, "resolved.*target key")

    def test_summary_counts_and_budget(self) -> None:
        for field in ("nodes", "edges", "unsupported_files"):
            with self.subTest(field=field):
                graph = example()
                counts = graph["summary"]
                if field == "unsupported_files":
                    counts = counts["coverage"]
                counts[field] += 1
                self.assert_rejected(graph, f"summary {field}")

        graph = example()
        graph["edges"][2]["resolution"] = "budget_exhausted"
        self.assert_rejected(graph, "complete.*partial")

    def test_missing_summary_and_truncated_line(self) -> None:
        lines = list(records(example()))
        with self.assertRaisesRegex(GraphError, "missing terminal summary"):
            verify_json_lines(iter(lines[:-1]))
        with self.assertRaisesRegex(GraphError, "invalid JSON"):
            verify_json_lines(iter([*lines[:-1], lines[-1][:-1]]))

    def test_stream_record_order(self) -> None:
        lines = list(records(example()))
        for bad_lines, error in (
            (lines[1:], "expected header"),
            ([lines[0], *lines], "duplicate header"),
            ([*lines[:-1], lines[1], lines[-1]], "node after edge"),
            ([*lines, lines[-1]], "after terminal summary"),
            ([lines[0], "", *lines[1:]], "invalid JSON"),
        ):
            with self.subTest(error=error), self.assertRaisesRegex(GraphError, error):
                verify_json_lines(iter(bad_lines))

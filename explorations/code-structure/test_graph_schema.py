"""Check prepared metadata fields through both permissive draft graph schema roots."""

from __future__ import annotations

import copy
import importlib.util
import json
import sys
import unittest
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))
from graph_schema import graph_schema
from graph_verify import GraphError, verify_document
from test_graph_verify import example, records


def prepared_metadata() -> dict[str, Any]:
    return {
        "schema": "fdu.graph/1",
        "inventory": {
            "roots": [{
                "key": "r0", "label": "fixture", "path": "/fixture", "report_position": 0,
                "status": {
                    "complete": True, "coverage": {"kind": "complete"},
                    "errors": [], "errors_omitted": 0,
                },
                "provenance": {
                    "source": "cold_scan", "freshness": "fresh", "scan_started_at": None,
                    "generated_at": "2026-12-05T00:00:00Z",
                    "tiers": {
                        "entries": {"source": "scanned", "freshness": "fresh", "observed_at_ns": 0},
                        "content": None,
                    },
                },
                "ignore_rules": {
                    "limits": {"budget": None, "line_limit": None},
                    "applied": 0, "rules": 0, "refused": 0, "refusals": [],
                },
            }],
            "revision": "fdu-capture-" + "a" * 32, "snapshot": "fdu-capture-" + "a" * 32,
            "scope": {
                "projection": "retained-directories-and-regular-files", "max_depth": None,
                "follow_symlinks": False, "one_filesystem": False, "exclude_special": False,
                "read_controls": True, "population": "include", "hidden_fingerprint": 0,
                "ignore_rules_fingerprint": 0, "type_rules_fingerprint": 0,
                "reducers_fingerprint": 0, "age_reference_ns": 0, "selection": "all-retained",
                "analyze": [], "roots": 1,
            },
            "producers": [],
        },
        "nodes": [
            {"key": "d:r0:u:", "kind": "dir", "root": "r0", "path": "", "parent": None,
                "attrs": {"size": 0, "allocated": 0, "mtime_ns": -1, "changed_ns": None}},
            {"key": "f:r0:u:61", "kind": "file", "root": "r0", "path": "a", "parent": "d:r0:u:",
                "attrs": {"size": 4, "allocated": 4096, "mtime_ns": 1, "changed_ns": -1}},
        ],
        "edges": [],
        "summary": {
            "complete": True, "nodes": 2, "edges": 0,
            "coverage": {
                "unread_files": 0, "unsupported_files": 0, "truncated_files": 0,
                "capped_files": 0, "unreliable_files": 0, "inventory_complete": True,
                "controls_complete": True, "unseen_files": 0, "units": [], "links": [],
            },
        },
    }


@unittest.skipUnless(importlib.util.find_spec("jsonschema") is not None, "requires the locked schema validator")
class GraphSchemaTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        from jsonschema import Draft202012Validator

        cls.document = Draft202012Validator(graph_schema("document"))
        cls.record = Draft202012Validator(graph_schema("record"))

    def assert_valid(self, graph: dict[str, Any]) -> None:
        self.document.validate(graph)
        for row in records(graph):
            self.record.validate(json.loads(row))

    def assert_invalid(self, graph: dict[str, Any]) -> None:
        self.assertTrue(list(self.document.iter_errors(graph)))
        self.assertTrue(any(list(self.record.iter_errors(json.loads(row))) for row in records(graph)))

    def test_prepared_complete_partial_and_stale_metadata_are_structurally_valid(self) -> None:
        graph = prepared_metadata()
        self.assert_valid(graph)
        root = graph["inventory"]["roots"][0]
        root["status"].update(complete=False, coverage={"kind": "partial", "reason": "inaccessible"},
            errors=[{"root": "r0", "path": "blocked", "kind": "permission", "message": "refused", "os_error": 13}])
        graph["summary"]["complete"] = False
        graph["summary"]["coverage"].update(inventory_complete=False, unseen_files=None)
        self.assert_valid(graph)
        root["status"].update(complete=True, coverage={"kind": "complete"}, errors=[])
        root["ignore_rules"]["refused"] = 1
        root["ignore_rules"]["refusals"] = [{"root": "r0", "path": ".gitignore", "reason": "budget"}]
        graph["summary"]["coverage"].update(inventory_complete=True, controls_complete=False, unseen_files=0)
        self.assert_valid(graph)
        root["ignore_rules"] = None
        root["provenance"].update(source="cache_only", freshness="stale")
        root["provenance"]["tiers"]["entries"].update(source="cached", freshness="stale", observed_at_ns=None)
        self.assert_valid(graph)

    def test_metadata_projection_requires_its_header_without_tightening_diagnostics(self) -> None:
        diagnostic = example()
        self.assert_valid(diagnostic)
        diagnostic["inventory"]["scope"] = {"selection": {"future": "diagnostic"}}
        diagnostic["inventory"]["future"] = {"unmodeled": True}
        self.assert_valid(diagnostic)
        for path in (
            ("snapshot",), ("roots", 0, "path"), ("roots", 0, "report_position"),
            ("roots", 0, "status"), ("roots", 0, "provenance"), ("roots", 0, "ignore_rules"),
            *(("scope", name) for name in prepared_metadata()["inventory"]["scope"] if name != "projection"),
        ):
            graph = prepared_metadata()
            target = graph["inventory"]
            for part in path[:-1]:
                target = target[part]
            del target[path[-1]]
            with self.subTest(path=path):
                self.assert_invalid(graph)

    def test_known_metadata_fields_reject_malformed_values_in_both_roots(self) -> None:
        changes = [
            (("inventory", "snapshot"), 7),
            (("inventory", "snapshot"), "not-a-prepared-capture-token"),
            (("inventory", "roots", 0, "report_position"), -1),
            (("inventory", "roots", 0, "status", "complete"), 1),
            (("inventory", "roots", 0, "status", "errors_omitted"), -1),
            (("inventory", "roots", 0, "status", "coverage", "kind"), "fresh"),
            (("inventory", "roots", 0, "provenance", "scan_started_at"), 0),
            (("inventory", "roots", 0, "provenance", "tiers", "entries", "observed_at_ns"), "0"),
            (("inventory", "roots", 0, "ignore_rules", "limits", "budget"), -1),
            (("inventory", "scope", "follow_symlinks"), "false"),
            (("inventory", "scope", "max_depth"), -1),
            (("inventory", "scope", "population"), "all"),
            (("inventory", "scope", "type_rules_fingerprint"), -1),
            (("inventory", "scope", "analyze"), ["graph"]),
            (("inventory", "producers"), [{"id": "unrequested", "version": 1}]),
            (("nodes", 0, "attrs", "size"), "0"),
            (("nodes", 1, "attrs", "allocated"), -1),
            (("nodes", 1, "attrs", "mtime_ns"), 1.5),
            (("nodes", 1, "attrs", "changed_ns"), False),
            (("summary", "coverage", "inventory_complete"), "true"),
            (("summary", "coverage", "controls_complete"), 0),
            (("summary", "coverage", "unseen_files"), -1),
            (("summary", "coverage", "units"), {}),
            (("summary", "coverage", "links"), None),
        ]
        for path, value in changes:
            graph = prepared_metadata()
            target = graph
            for part in path[:-1]:
                target = target[part]
            target[path[-1]] = value
            with self.subTest(path=path):
                self.assert_invalid(graph)

    def test_native_identity_grammar_is_shared_by_roots_nodes_and_issues(self) -> None:
        for encoding, valid_hex, invalid_hex in (("unix-bytes", "61ff", "xyz"), ("windows-wtf16le", "610000d8", "610")):
            graph = prepared_metadata()
            root = graph["inventory"]["roots"][0]
            root["status"]["errors"] = [{"root": "r0", "kind": "disappeared", "message": "gone", "path": "a�"}]
            root["ignore_rules"]["refusals"] = [{"root": "r0", "path": "a�", "reason": "line_limit"}]
            for path, field in (
                (("inventory", "roots", 0), "label_raw"),
                (("inventory", "roots", 0), "path_raw"),
                (("nodes", 1), "path_raw"),
                (("inventory", "roots", 0, "status", "errors", 0), "path_raw"),
                (("inventory", "roots", 0, "ignore_rules", "refusals", 0), "path_raw"),
            ):
                changed = copy.deepcopy(graph)
                target = changed
                for part in path:
                    target = target[part]
                target[field] = {"encoding": encoding, "hex": valid_hex}
                self.assert_valid(changed)
                target[field]["hex"] = invalid_hex
                self.assert_invalid(changed)

    def test_schema_leaves_identity_equality_and_counts_to_stateful_replay(self) -> None:
        graph = prepared_metadata()
        graph["inventory"]["revision"] = "a-different-nonempty-identity"
        graph["summary"]["nodes"] = 99
        self.assert_valid(graph)
        with self.assertRaisesRegex(GraphError, "summary nodes"):
            verify_document(graph)


if __name__ == "__main__":
    unittest.main()

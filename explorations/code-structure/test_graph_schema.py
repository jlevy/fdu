"""Check prepared graph projections through both permissive draft schema roots."""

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
from qualify_prepared_metadata_graph import qualify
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


PYTHON_PROJECTION = "retained-directories-and-regular-files-with-python-declarations"
PYTHON_UNIT = "python-declarations"


def prepared_python() -> dict[str, Any]:
    graph = prepared_metadata()
    producer = "fixture-python-declarations"
    graph["inventory"]["scope"].update(
        projection=PYTHON_PROJECTION, analyze=[PYTHON_UNIT], offsets="original-source-bytes",
        declaration_kinds=["class", "function", "method", "constructor"], links=[],
        admission_limits={"source_bytes": 4096, "declarations": 16, "retained_bytes": 32768,
            "retained_files": 8, "retained_declarations": 64},
    )
    graph["inventory"]["producers"] = [{"id": producer, "version": 1, "options_fingerprint": 7,
        "dialect": "python", "contract": "class-def-async-def", "inputs": ["source-bytes"]}]
    file_key = "f:r0:u:736f757263652e7079"
    source = graph["nodes"][1]
    source.update(key=file_key, path="source.py", coverage=[{
        "producer": producer, "unit": PYTHON_UNIT, "outcome": "complete",
    }])
    source["attrs"]["size"] = 133
    note = copy.deepcopy(source)
    note.update(key="f:r0:u:6e6f7465732e747874", path="notes.txt")
    note["attrs"]["size"] = 6
    note["coverage"][0]["outcome"] = "inapplicable"
    graph["nodes"].append(note)
    for kind, name, asynchronous, owner, start, end, name_start, name_end, header_end in (
        ("class", "C", False, None, 3, 114, 9, 10, 11),
        ("constructor", "__init__", False, 3, 17, 41, 21, 29, 36),
        ("method", "m", True, 3, 47, 114, 57, 58, 65),
        ("function", "inner", False, 47, 75, 92, 79, 84, 87),
        ("function", "top", False, None, 116, 131, 120, 123, 126),
    ):
        graph["nodes"].append({"key": f"e:{file_key}:{start}", "kind": "entity", "file": file_key,
            "parent": file_key if owner is None else f"e:{file_key}:{owner}",
            "entity_kind": kind, "name": name, "producer": producer, "async": asynchronous,
            "start": start, "end": end, "name_start": name_start, "name_end": name_end,
            "header_end": header_end})
    graph["summary"]["nodes"] = len(graph["nodes"])
    graph["summary"]["coverage"]["units"] = [{"unit": PYTHON_UNIT, "producer": producer,
        "complete": True, "files": 2, "prepared": 1, "inapplicable": 1, "refused": 0,
        "bytes_read": 133, "admitted_bytes": 311, "declarations": 5}]
    return graph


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
                for malformed in (invalid_hex, valid_hex + "\n"):
                    target[field]["hex"] = malformed
                    with self.subTest(encoding=encoding, path=path, malformed=malformed):
                        self.assert_invalid(changed)

    def test_capture_token_rejects_terminal_newlines_in_both_roots(self) -> None:
        for suffix in ("", "\n", "\r", "\n\n", "x"):
            graph = prepared_metadata()
            graph["inventory"]["snapshot"] += suffix
            with self.subTest(suffix=suffix):
                if suffix:
                    self.assert_invalid(graph)
                else:
                    self.assert_valid(graph)

    def test_refused_control_qualifier_pins_original_fixture_beyond_report_agreement(self) -> None:
        graph = prepared_metadata()
        root = graph["inventory"]["roots"][0]
        root.update(label="partial", path="/fixture/partial")
        root["ignore_rules"]["limits"].update(budget=0, line_limit=16384)
        root["ignore_rules"].update(
            refused=1,
            refusals=[
                {
                    "root": "r0",
                    "path": ".gitignore",
                    "reason": "budget",
                }
            ],
        )
        graph["nodes"] = [graph["nodes"][0]]
        for path, size in ((".gitignore", 9), ("source.txt", 4)):
            graph["nodes"].append(
                {
                    "key": f"f:r0:u:{path.encode().hex()}",
                    "kind": "file",
                    "root": "r0",
                    "path": path,
                    "parent": "d:r0:u:",
                    "attrs": {"size": size, "allocated": 4096, "mtime_ns": 0, "changed_ns": None},
                }
            )
        graph["summary"].update(complete=False, nodes=3)
        graph["summary"]["coverage"]["controls_complete"] = False

        def replay(changed: dict[str, Any]) -> dict[str, Any]:
            # The report deliberately follows the mutated graph. Agreement alone
            # cannot establish the fixture's independent file inventory and sizes.
            report = {
                "root": root["path"],
                "reports": [
                    {
                        "files": [
                            {"kind": "file", "path": node["path"], "bytes": node["attrs"]["size"]}
                            for node in changed["nodes"]
                            if node["kind"] == "file"
                        ]
                    }
                ],
            }
            return qualify(
                "refused-controls",
                json.dumps(changed).encode(),
                ("\n".join(records(changed)) + "\n").encode(),
                json.dumps(report).encode(),
            )

        self.assertEqual(replay(graph)["files"], 2)
        missing = copy.deepcopy(graph)
        missing["nodes"].pop(1)
        missing["summary"]["nodes"] = 2
        changed_size = copy.deepcopy(graph)
        changed_size["nodes"][1]["attrs"]["size"] = 999
        partial_status = copy.deepcopy(graph)
        partial_status["inventory"]["roots"][0]["status"]["coverage"] = {
            "kind": "partial",
            "reason": "failed",
        }
        extra = copy.deepcopy(graph)
        extra["nodes"].append(
            {**extra["nodes"][0], "key": "d:r0:u:6578747261", "path": "extra", "parent": "d:r0:u:"}
        )
        extra["summary"]["nodes"] = 4
        for label, changed in (
            ("missing-control", missing),
            ("wrong-size", changed_size),
            ("partial-status", partial_status),
            ("extra-directory", extra),
        ):
            with self.subTest(label=label), self.assertRaises(ValueError):
                replay(changed)

    def test_schema_leaves_identity_equality_and_counts_to_stateful_replay(self) -> None:
        graph = prepared_metadata()
        graph["inventory"]["revision"] = "a-different-nonempty-identity"
        graph["summary"]["nodes"] = 99
        self.assert_valid(graph)
        with self.assertRaisesRegex(GraphError, "summary nodes"):
            verify_document(graph)


    def test_prepared_python_contract_accepts_complete_inapplicable_and_typed_refusals(self) -> None:
        self.assert_valid(prepared_python())
        for outcome, stage, reason in (
            ("inapplicable", None, None),
            ("unreliable", "population", "population_unknown"),
            ("unread", "source", "io_error"),
            ("unsupported", "source", "invalid_utf8"),
            ("unsupported", "source", "unsupported_encoding"),
            ("unsupported", "source", "binary"),
            ("unsupported", "source", "unsupported"),
            ("unreliable", "source", "changed_during_read"),
            ("unsupported", "provider", "unsupported"),
            ("unreliable", "provider", "failed"),
            *(("capped", "admission", reason) for reason in (
                "source_bytes", "declarations", "retained_bytes", "retained_files",
                "retained_declarations", "allocation")),
            *(("unreliable", "admission", reason) for reason in (
                "not_prepared", "identity", "input", "invalid_declaration")),
        ):
            graph = prepared_python()
            graph["nodes"] = graph["nodes"][:3]
            coverage = graph["nodes"][1]["coverage"][0]
            coverage["outcome"] = outcome
            if stage is not None:
                coverage.update(stage=stage, reason=reason)
            graph["summary"].update(complete=outcome == "inapplicable", nodes=3)
            unit = graph["summary"]["coverage"]["units"][0]
            unit.update(complete=outcome == "inapplicable", prepared=0, declarations=0,
                inapplicable=2 if outcome == "inapplicable" else 1,
                refused=0 if outcome == "inapplicable" else 1)
            if outcome != "inapplicable":
                graph["summary"]["coverage"][f"{outcome}_files"] = 1
            with self.subTest(outcome=outcome, stage=stage, reason=reason):
                self.assert_valid(graph)

    def test_python_header_requires_shared_capture_and_explicit_producer_contract(self) -> None:
        graph = prepared_python()
        required = [
            ("snapshot",), ("roots", 0, "status"), ("roots", 0, "provenance"),
            ("roots", 0, "ignore_rules"), ("roots", 0, "report_position"),
            *(("scope", field) for field in graph["inventory"]["scope"] if field != "projection"),
            *(("producers", 0, field) for field in graph["inventory"]["producers"][0]),
            *(("scope", "admission_limits", field) for field in graph["inventory"]["scope"]["admission_limits"]),
        ]
        for path in required:
            changed = copy.deepcopy(graph)
            target = changed["inventory"]
            for part in path[:-1]:
                target = target[part]
            del target[path[-1]]
            with self.subTest(path=path):
                self.assert_invalid(changed)
        changes = [
            (("scope", "analyze"), []),
            (("scope", "offsets"), "decoded-characters"),
            (("scope", "declaration_kinds"), ["class", "function"]),
            (("scope", "links"), ["imports"]),
            (("scope", "admission_limits", "source_bytes"), -1),
            (("scope", "admission_limits", "declarations"), True),
            (("producers",), []),
            (("producers",), graph["inventory"]["producers"] * 2),
            (("producers", 0, "options_fingerprint"), -1),
            (("producers", 0, "dialect"), "javascript"),
            (("producers", 0, "contract"), "whole-python-graph"),
            (("producers", 0, "inputs"), []),
        ]
        for path, value in changes:
            changed = copy.deepcopy(graph)
            target = changed["inventory"]
            for part in path[:-1]:
                target = target[part]
            target[path[-1]] = value
            with self.subTest(path=path, value=value):
                self.assert_invalid(changed)
        graph["inventory"]["scope"]["declaration_kinds"].reverse()
        graph["inventory"]["scope"]["admission_limits"]["source_bytes"] = 0
        graph["inventory"]["future"] = {"unmodeled": True}
        self.assert_valid(graph)

    def test_python_tagged_outcomes_reject_missing_or_inconsistent_typed_refusals(self) -> None:
        for coverage in (
            {"outcome": "capped"},
            {"outcome": "truncated", "stage": "admission", "reason": "source_bytes"},
            {"outcome": "complete", "stage": "provider", "reason": "unsupported"},
            {"outcome": "inapplicable", "reason": "unsupported"},
            {"outcome": "unreliable", "stage": "unknown", "reason": "unknown"},
            {"outcome": "unread", "stage": "source", "reason": "changed_during_read"},
            {"outcome": "unsupported", "stage": "provider", "reason": "failed"},
            {"outcome": "unreliable", "stage": "admission", "reason": "retained_files"},
            {"outcome": "capped", "stage": "admission", "reason": "invalid_declaration"},
            {"outcome": "capped", "stage": "admission", "reason": "invented_limit"},
        ):
            graph = prepared_python()
            graph["nodes"][1]["coverage"][0] = {
                "producer": "fixture-python-declarations", "unit": PYTHON_UNIT, **coverage,
            }
            with self.subTest(coverage=coverage):
                self.assert_invalid(graph)

    def test_python_entities_and_summary_reject_malformed_known_fields_in_both_roots(self) -> None:
        changes = [
            (("nodes", 3, "async"), "false"),
            (("nodes", 3, "start"), -1),
            (("nodes", 3, "end"), 1.5),
            (("nodes", 3, "name_start"), True),
            (("nodes", 3, "name_end"), "10"),
            (("nodes", 3, "header_end"), None),
            (("summary", "coverage", "units", 0, "producer"), None),
            (("summary", "coverage", "units", 0, "complete"), "true"),
            *((("summary", "coverage", "units", 0, field), -1) for field in (
                "files", "prepared", "inapplicable", "refused", "bytes_read", "admitted_bytes", "declarations")),
        ]
        for path, value in changes:
            graph = prepared_python()
            target = graph
            for part in path[:-1]:
                target = target[part]
            target[path[-1]] = value
            with self.subTest(path=path):
                self.assert_invalid(graph)
        for field in prepared_python()["summary"]["coverage"]["units"][0]:
            if field == "unit":
                continue
            graph = prepared_python()
            del graph["summary"]["coverage"]["units"][0][field]
            with self.subTest(missing=field):
                self.assert_invalid(graph)

    def test_document_header_requires_python_fields_that_stream_records_cannot_identify(self) -> None:
        removals = [
            ("nodes", 0, "attrs"), ("nodes", 1, "attrs"), ("nodes", 1, "coverage"),
            ("nodes", 1, "coverage", 0, "unit"),
            *(("nodes", 3, field) for field in ("async", "start", "end", "name_start", "name_end", "header_end")),
            ("summary", "coverage", "units", 0, "unit"),
            *(("summary", "coverage", field) for field in (
                "inventory_complete", "controls_complete", "unseen_files", "units", "links")),
        ]
        for path in removals:
            graph = prepared_python()
            target = graph
            for part in path[:-1]:
                target = target[part]
            del target[path[-1]]
            with self.subTest(path=path):
                self.assertTrue(list(self.document.iter_errors(graph)))
                for row in records(graph):
                    self.record.validate(json.loads(row))
        for path, value in (
            (("nodes", 1, "coverage"), []),
            (("nodes", 3, "entity_kind"), "type_alias"),
            (("nodes", 3, "async"), True),
            (("nodes", 4, "name"), "not_the_constructor"),
            (("summary", "edges"), 1),
            (("summary", "coverage", "truncated_files"), 1),
            (("summary", "coverage", "units"), []),
            (("summary", "coverage", "links"), ["imports"]),
            (("edges",), example()["edges"][:1]),
        ):
            graph = prepared_python()
            target = graph
            for part in path[:-1]:
                target = target[part]
            target[path[-1]] = value
            with self.subTest(path=path):
                self.assertTrue(list(self.document.iter_errors(graph)))
                for row in records(graph):
                    self.record.validate(json.loads(row))

    def test_python_schema_leaves_source_ranges_joins_and_completeness_arithmetic_to_replay(self) -> None:
        graph = prepared_python()
        graph["nodes"][3].update(start=999, end=1, parent="unknown-parent")
        graph["summary"]["coverage"]["units"][0].update(prepared=99, complete=False)
        self.assert_valid(graph)


if __name__ == "__main__":
    unittest.main()

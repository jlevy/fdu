"""Reject incomplete, stale, altered, or incorrectly accounted retained captures."""

from __future__ import annotations

import copy
import hashlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path, PurePosixPath
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from collect_python_module_class_links import class_links
from compare_python_corpus import native
from compare_python_imported_class_links import compiler_projection
from compare_retained_python_corpus import (
    GRAPH_PRODUCER,
    IMPORT_PRODUCER,
    PRODUCER,
    check_receipt,
    limits_for,
    qualify_capture,
    qualify_import_facts,
)
from qualify_retained_python_graph import expected_graph, qualify_graph


class RetainedCorpusTest(unittest.TestCase):
    def setUp(self):
        self.records = []
        pins = []
        for name, text in [
            ("src/a.py", ""),
            ("src/café.py", "\ufeffclass Café:\r\n    async def K(self): pass\r\n"),
            (
                "src/z.py",
                "from pkg import Base as External\nclass A: pass\nclass B(A, External): pass\n",
            ),
        ]:
            source = text.encode("utf-8")
            expected, error, count = native(source, name)
            self.assertIsNone(error)
            self.records.append(
                {
                    "record": "source",
                    "file": name,
                    "file_key": "f:r0:u:" + str(Path(name)).encode().hex(),
                    "status": "committed",
                    "source": text,
                    "bytes": len(source),
                    "declarations": expected,
                }
            )
            pins.append(
                {
                    "path": name,
                    "bytes": len(source),
                    "sha256": hashlib.sha256(source).hexdigest(),
                    "git_blob": hashlib.sha1(
                        f"blob {len(source)}\0".encode() + source, usedforsecurity=False
                    ).hexdigest(),
                    "native_records": count,
                    "matched": count,
                    "status": "exact",
                    "missing": [],
                    "extra": [],
                    "different": [],
                    "order_mismatch": False,
                }
            )
        inventory = hashlib.sha256(
            "".join(f"{r['git_blob']}\t{r['path']}\n" for r in pins).encode()
        ).hexdigest()
        count = sum(row["native_records"] for row in pins)
        size = sum(row["bytes"] for row in pins)
        self.cohort = {
            "commit": "a" * 40,
            "inventory": inventory,
            "files": len(pins),
            "declarations": count,
            "bytes": size,
        }
        self.receipt = {
            "schema": 1,
            "projection": "python-source-declarations-v1",
            "oracle": {"name": "CPython AST and tokenize", "version": "3.12.13"},
            "source_commit": self.cohort["commit"],
            "source_manifest_sha256": inventory,
            "files": pins,
            "summary": {
                "files": len(pins),
                "exact_files": len(pins),
                "native_records": count,
                "exact_records": count,
            },
        }
        self.limits = limits_for(self.cohort)
        self.summary = {
            "record": "summary",
            "files": len(pins),
            "bytes": size,
            "declarations": count,
            "retained_bytes": size
            + count * 32
            + sum(2 * len(r["path"].encode()) for r in pins),
            "row_bytes": 32,
            "worker_starts": 1,
            "metrics_preserved": True,
            "producer": PRODUCER,
            "version": 1,
            "options": 0,
            "limits": self.limits,
        }

    def qualify(self, records=None, summary=None, receipt=None, *, imports=False):
        capture = io.StringIO(
            "".join(
                json.dumps(row) + "\n"
                for row in [
                    *(self.records if records is None else records),
                    self.summary if summary is None else summary,
                ]
            )
        )
        return qualify_capture(
            capture,
            self.receipt if receipt is None else receipt,
            self.limits,
            Path("unused"),
            imports=imports,
        )

    @patch("compare_retained_python_corpus.compare")
    def test_exact_original_ranges_owner_empty_file_and_totals(self, candidate):
        candidate.side_effect = lambda _binary, _source, expected, *_args: {
            "status": "exact",
            "matched": len(expected),
        }
        check_receipt(self.receipt, self.cohort)
        result = self.qualify()
        self.assertEqual(result["summary"], self.summary)
        self.assertEqual(candidate.call_count, 3)
        self.assertEqual(result["files"][0]["retained_declarations"], 0)
        self.assertEqual(result["files"][1]["file_key"], self.records[1]["file_key"])
        self.assertEqual(
            self.records[1]["declarations"][1][2], 3
        )  # BOM-adjusted class owner.

    @patch("compare_retained_python_corpus.compare")
    def test_refuse_missing_duplicate_reordered_source_or_changed_fact(self, candidate):
        candidate.side_effect = lambda _binary, _source, expected, *_args: {
            "status": "exact",
            "matched": len(expected),
        }
        variants = [self.records[:1], self.records * 2, list(reversed(self.records))]
        for field, value in [
            ("status", "stale"),
            ("source", "pass\n"),
            ("declarations", []),
            ("file_key", self.records[0]["file_key"]),
        ]:
            records = copy.deepcopy(self.records)
            records[1][field] = value
            variants.append(records)
        for column, value in [
            (2, None),
            (3, 0),
            (4, 1),
            (5, 0),
            (6, 1),
            (7, 1),
            (0, "function"),
            (1, "K"),
        ]:
            records = json.loads(json.dumps(self.records))
            records[1]["declarations"][1][column] = value
            variants.append(records)
        for records in variants:
            with self.subTest(records=records), self.assertRaises(ValueError):
                self.qualify(records=records)

    @patch("compare_retained_python_corpus.compare")
    def test_refuse_accounting_identity_caps_and_failed_full_source(self, candidate):
        candidate.side_effect = lambda _binary, _source, expected, *_args: {
            "status": "exact",
            "matched": len(expected),
        }
        for field, value in [
            ("retained_bytes", 0),
            ("row_bytes", True),
            ("worker_starts", 2),
            ("metrics_preserved", False),
            ("producer", "another"),
            ("version", 2),
            ("options", 1),
            ("declarations", 0),
            ("limits", {}),
            ("extra", 1),
        ]:
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.qualify(summary=self.summary | {field: value})
        candidate.side_effect = None
        candidate.return_value = {"status": "mismatch", "matched": 0}
        with self.assertRaisesRegex(ValueError, "full-source"):
            self.qualify()

    def test_refuse_unqualified_or_partial_previous_receipt(self):
        for key, value in [
            ("source_commit", "b" * 40),
            ("source_manifest_sha256", "0" * 64),
            ("projection", "python-source-imports-v1"),
            ("summary", {}),
        ]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                check_receipt(self.receipt | {key: value}, self.cohort)
        receipt = copy.deepcopy(self.receipt)
        receipt["files"][1]["different"] = ["changed range"]
        with self.assertRaises(ValueError):
            check_receipt(receipt, self.cohort)

    @patch("compare_retained_python_corpus.compare")
    def test_import_witness_requires_complete_accounted_original_facts(self, candidate):
        candidate.side_effect = lambda _binary, _source, expected, *_args: {
            "status": "exact",
            "matched": len(expected),
        }
        records = copy.deepcopy(self.records)
        widths = {"class_base": 24, "import_base": 96, "class_export": 24}
        charged = 0
        for row in records:
            original = row["source"].encode()
            name = row["file"]
            result = compiler_projection(original, PurePosixPath(name))
            classes = sorted(result["classes"].items())
            row["class_bases"] = class_links(original, name)
            row["import_facts"] = {"classes": classes, "bases": result["bases"]}
            charged += len(result["bases"]) * (
                widths["class_base"] + widths["import_base"]
            )
            charged += sum(
                widths["class_export"] + len(key.encode()) for key, _ in classes
            )
        charged += len(b"ExternalBasepkg")
        summary = self.summary | {
            "producer": IMPORT_PRODUCER,
            "relationship_row_bytes": widths,
            "retained_bytes": self.summary["retained_bytes"] + charged,
        }
        result = self.qualify(records=records, summary=summary, imports=True)
        self.assertEqual(result["files"][-1]["relationship_facts"]["direct_imports"], 1)
        last = records[-1]["import_facts"]
        self.assertEqual(last["bases"][1]["member"], "Base")
        for field, value in [
            ("binding", "Unrelated"),
            ("member", "Other"),
            ("import_span", [0, 4]),
            ("module", None),
            ("outcome", "no_prior_import"),
        ]:
            modified = copy.deepcopy(records)
            modified[-1]["import_facts"]["bases"][1][field] = value
            with (
                self.subTest(field=field),
                self.assertRaisesRegex(
                    ValueError, "imported-base or direct class facts differ"
                ),
            ):
                self.qualify(records=modified, summary=summary, imports=True)
        modified = copy.deepcopy(records)
        modified[-1]["import_facts"]["classes"].pop(0)
        with self.assertRaisesRegex(
            ValueError, "imported-base or direct class facts differ"
        ):
            self.qualify(records=modified, summary=summary, imports=True)
        with self.assertRaisesRegex(ValueError, "accounting"):
            self.qualify(
                records=records,
                summary=summary | {"retained_bytes": self.summary["retained_bytes"]},
                imports=True,
            )

    def test_written_import_dependencies_require_every_alias(self):
        source = b"def load():\n    from .pkg import A, B as C\n"
        imports = [
            [
                "from_import",
                "pkg",
                1,
                0,
                16,
                42,
                [["A", None, 33, 34], ["B", "C", 36, 42]],
            ]
        ]
        record = {
            "class_bases": [],
            "import_facts": {"classes": [], "bases": [], "dependencies": imports},
        }
        facts = qualify_import_facts(
            record, source, "pkg/loader.py", 2, dependencies=True
        )
        self.assertEqual(
            (facts["statement"], facts["alias"], facts["dependency_utf8_bytes"]), (1, 2, 6)
        )
        with self.assertRaisesRegex(ValueError, "dependency facts exceed their limit"):
            qualify_import_facts(record, source, "pkg/loader.py", 1, dependencies=True)
        imports[0][-1].pop()
        with self.assertRaisesRegex(ValueError, "written import dependencies differ"):
            qualify_import_facts(record, source, "pkg/loader.py", 2, dependencies=True)

    @patch("compare_retained_python_corpus.compare")
    def test_class_graph_refuses_wrong_anchor_and_unfinished_stream(self, candidate):
        candidate.side_effect = lambda _binary, _source, expected, *_args: {
            "status": "exact",
            "matched": len(expected),
        }
        files = self.qualify()["files"]
        with tempfile.TemporaryDirectory(
            prefix="fdu-retained-graph-control-"
        ) as scratch:
            root = Path(scratch)
            (root / "src").mkdir()
            for record in self.records:
                (root / record["file"]).write_bytes(record["source"].encode())
            nodes, edges, classes = expected_graph(files, root, GRAPH_PRODUCER)
            self.assertEqual(classes, 3)
            self.assertEqual(
                [edge["resolution"] for edge in edges.values()],
                ["resolved", "unresolved"],
            )
            header = {
                "record": "header",
                "schema": "fdu.graph/1",
                "inventory": {
                    "roots": [{"key": "r0", "label": "python-corpus"}],
                    "revision": "retained-class-proof",
                    "scope": {"selection": "python-file-owned-classes-and-bases"},
                    "producers": [{"id": GRAPH_PRODUCER, "version": 1}],
                },
            }
            summary = {
                "record": "summary",
                "summary": {
                    "nodes": len(nodes),
                    "edges": len(edges),
                    "complete": True,
                    "coverage": {
                        f"{name}_files": 0
                        for name in (
                            "unread",
                            "unsupported",
                            "truncated",
                            "capped",
                            "unreliable",
                        )
                    },
                },
            }
            rows = [
                header,
                *({"record": "node", "node": node} for node in nodes.values()),
                *({"record": "edge", "edge": edge} for edge in edges.values()),
                summary,
            ]

            def stream(values):
                return io.StringIO("".join(json.dumps(row) + "\n" for row in values))

            self.assertEqual(
                qualify_graph(stream(rows), files, root, GRAPH_PRODUCER)[
                    "resolved_edges"
                ],
                1,
            )
            with self.assertRaisesRegex(ValueError, "terminal summary"):
                qualify_graph(stream(rows[:-1]), files, root, GRAPH_PRODUCER)
            mutated = copy.deepcopy(rows)
            entity = next(
                row["node"]
                for row in mutated
                if row.get("node", {}).get("kind") == "entity"
            )
            entity["name_start"] -= 1
            with self.assertRaisesRegex(
                ValueError, "differs from original source or report"
            ):
                qualify_graph(stream(mutated), files, root, GRAPH_PRODUCER)
            mutated = copy.deepcopy(rows)
            edge = next(record["edge"] for record in mutated if "edge" in record)
            edge["to"] = edge["from"]
            with self.assertRaisesRegex(
                ValueError, "differs from original source or report"
            ):
                qualify_graph(stream(mutated), files, root, GRAPH_PRODUCER)
            source = root / self.records[1]["file"]
            source.write_bytes(
                source.read_bytes().replace("Café".encode(), "Cafè".encode())
            )
            with self.assertRaisesRegex(ValueError, "staged original bytes changed"):
                qualify_graph(stream(rows), files, root, GRAPH_PRODUCER)


if __name__ == "__main__":
    unittest.main()

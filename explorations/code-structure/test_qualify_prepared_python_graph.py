"""Check independent admission to the public Python graph wire replay."""

from __future__ import annotations

import copy
import json
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from qualify_prepared_python_graph import (
    compare_capture_encodings,
    compare_capture_scope,
    cpython_facts,
)
from test_graph_schema import prepared_python
from test_graph_verify import records


class PreparedPythonGraphQualificationTest(unittest.TestCase):
    def test_capture_scope_keeps_all_shared_fields(self):
        metadata = {
            "projection": "retained-directories-and-regular-files",
            "analyze": [],
            "follow_symlinks": False,
            "max_depth": None,
            "type_rules_fingerprint": 1,
        }
        python = {
            **metadata,
            "projection": "retained-directories-and-regular-files-with-python-declarations",
            "analyze": ["python-declarations"],
            "offsets": "original-source-bytes",
            "links": [],
            "declaration_kinds": ["function"],
            "admission_limits": {"source_bytes": 64},
        }
        compare_capture_scope(python, metadata)
        for key, value in (
            ("follow_symlinks", True),
            ("max_depth", 0),
            ("type_rules_fingerprint", True),
            ("later_scope_field", 10),
        ):
            with (
                self.subTest(key=key),
                self.assertRaisesRegex(ValueError, "captured scope differs"),
            ):
                compare_capture_scope({**python, key: value}, metadata)
        with self.assertRaisesRegex(ValueError, "captured scope differs"):
            compare_capture_scope(python, {**metadata, "later_scope_field": 10})
        for scope in (
            {key: value for key, value in python.items() if key != "projection"},
            {**python, "projection": "unrecognized-projection"},
            {**python, "analyze": []},
        ):
            with (
                self.subTest(scope=scope),
                self.assertRaisesRegex(ValueError, "Python declaration projection"),
            ):
                compare_capture_scope(scope, metadata)

    def test_unpinned_version_or_disabled_assertions_cannot_supply_oracle_facts(self):
        for field, value in (
            ("implementation", SimpleNamespace(name="pypy")),
            ("version_info", (3, 13, 7)),
            ("flags", SimpleNamespace(optimize=1)),
        ):
            with (
                self.subTest(field=field),
                patch.object(sys, field, value),
                self.assertRaisesRegex(ValueError, "CPython 3.12.13 with assertions enabled"),
            ):
                cpython_facts(b"")


def captured_encodings():
    document = prepared_python()
    metadata = copy.deepcopy(document)
    metadata["inventory"]["producers"] = []
    scope = metadata["inventory"]["scope"]
    for field in ("offsets", "declaration_kinds", "links", "admission_limits"):
        del scope[field]
    scope.update(projection="retained-directories-and-regular-files", analyze=[])
    metadata["nodes"] = [node for node in metadata["nodes"] if node["kind"] != "entity"]
    for node in metadata["nodes"]:
        node.pop("coverage", None)
    metadata["summary"]["nodes"] = len(metadata["nodes"])
    metadata["summary"]["coverage"]["units"] = []
    return document, metadata


def compare_captured(document, metadata):
    return compare_capture_encodings(
        json.dumps(document).encode(),
        ("\n".join(records(document)) + "\n").encode(),
        json.dumps(metadata).encode(),
        True,
    )


class CapturedMetadataValidationTest(unittest.TestCase):
    def test_paired_metadata_requires_its_structural_contract(self):
        document, metadata = captured_encodings()
        compare_captured(document, metadata)
        for path, value in (
            (("inventory", "roots", 0, "status", "complete"), 1),
            (("inventory", "roots", 0, "report_position"), False),
            (("inventory", "roots", 0, "provenance", "tiers", "entries", "observed_at_ns"), False),
            (("nodes", 0, "attrs", "size"), False),
            (("nodes", 1, "attrs", "mtime_ns"), True),
            (("inventory", "producers"), [{"id": "unexpected", "version": 1}]),
        ):
            changed = copy.deepcopy(metadata)
            target = changed
            for field in path[:-1]:
                target = target[field]
            target[path[-1]] = value
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, r"metadata\.json:"):
                compare_captured(document, changed)

    def test_shared_extension_facts_preserve_json_value_types(self):
        for path, message in (
            (("inventory", "roots", 0), "capture roots differs"),
            (("nodes", 0, "attrs"), "paths or retained file facts differ"),
        ):
            document, metadata = captured_encodings()
            document_target, metadata_target = document, metadata
            for field in path:
                document_target = document_target[field]
                metadata_target = metadata_target[field]
            document_target["future_fact"] = True
            metadata_target["future_fact"] = 1
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, message):
                compare_captured(document, metadata)

    def test_paired_encoding_generation_times_can_differ(self):
        document, metadata = captured_encodings()
        metadata["inventory"]["roots"][0]["provenance"]["generated_at"] = "2026-12-06T00:00:00Z"
        self.assertTrue(compare_captured(document, metadata)["summary"]["complete"])


if __name__ == "__main__":
    unittest.main()

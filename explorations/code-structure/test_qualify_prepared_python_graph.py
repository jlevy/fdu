"""Check independent admission to the public Python graph wire replay."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from qualify_prepared_python_graph import compare_capture_scope, cpython_facts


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


if __name__ == "__main__":
    unittest.main()

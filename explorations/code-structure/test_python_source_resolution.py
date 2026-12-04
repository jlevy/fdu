"""Boundary controls for pinned Python source-module target comparison."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from atomic_write import write_text_atomic
from compare_python_source_resolution import (
    directories,
    import_queries,
    inventory_target,
    lookup_query,
    python_target,
)


class SourceModuleTargets(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="fdu-python-target-controls-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.files = {
            PurePosixPath(name)
            for name in (
                "regular.py",
                "regular/__init__.py",
                "regular/child.py",
                "regular/_native.pyi",
                "plain.py",
                "plain/inside.py",
                "ns/child.py",
                "only_namespace/data.txt",
                "typed.pyi",
            )
        }
        self.dirs = directories(self.files)
        for directory in self.dirs:
            (self.root / directory).mkdir(parents=True, exist_ok=True)
        for path in self.files:
            if path.suffix == ".py":
                write_text_atomic(
                    self.root / path,
                    'raise RuntimeError("must never execute a project module")\n',
                )

    def test_package_precedence_namespace_and_missing_targets(self):
        expected = {
            "regular": ("source", "regular/__init__.py"),
            "regular.child": ("source", "regular/child.py"),
            "regular.missing": ("missing_local", None),
            "plain": ("source", "plain.py"),
            "plain.inside": ("not_package", None),
            "ns": ("namespace", "ns"),
            "ns.child": ("source", "ns/child.py"),
            "ns.absent": ("missing_local", None),
            "only_namespace": ("namespace", "only_namespace"),
            "typed": ("external", None),
            "unknown.child": ("external", None),
        }
        for name, target in expected.items():
            with self.subTest(name=name):
                self.assertEqual(inventory_target(name, self.files, self.dirs), target)
                self.assertEqual(python_target(name, self.root), target)

    def test_retain_stub_and_relative_boundaries(self):
        source = b"""\
from __future__ import annotations
from . import _native as native
from ._native import version
from .child import Widget as alias
from . import *
from .. import bad
from plain import value
import plain, ns.child
"""
        relative = PurePosixPath("regular/child.py")
        records = [
            lookup_query(query, relative, self.files, self.dirs, self.root)
            for query in sorted(import_queries(source, relative))
        ]
        self.assertEqual(len(records), 8)
        self.assertTrue(all(record["exact"] for record in records))
        self.assertEqual(
            [(r["module"], r["candidate"], r["stub_target"]) for r in records],
            [
                ("regular._native", ("missing_local", None), "regular/_native.pyi"),
                ("regular._native", ("missing_local", None), "regular/_native.pyi"),
                ("regular.child", ("source", "regular/child.py"), None),
                ("regular", ("source", "regular/__init__.py"), None),
                (None, ("invalid_relative", None), None),
                ("plain", ("source", "plain.py"), None),
                ("plain", ("source", "plain.py"), None),
                ("ns.child", ("source", "ns/child.py"), None),
            ],
        )


if __name__ == "__main__":
    unittest.main()

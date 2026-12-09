"""Held-out topology controls for qualified Python import occurrences."""

from __future__ import annotations

import copy
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from qualify_captured_python_module_cycles import project_cycles, qualify_cycle_stream
from qualify_captured_python_module_inventory import expected_sources
from test_qualify_captured_python_module_inventory import fixture, runner_rows, stream


def named_edges(graph, relation):
    names = [vertex["name"] for vertex in graph["vertices"]]
    return {(names[source], names[target]) for source, target in graph[relation]["edges"]}


def named_cycles(graph, relation):
    names = [vertex["name"] for vertex in graph["vertices"]]
    return [
        tuple(names[index] for index in component["members"])
        for component in graph[relation]["components"]
        if component["cyclic"]
    ]


class CapturedModuleCycleTests(unittest.TestCase):
    def test_diamond_self_loop_and_mutual_cycle(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            manifest = fixture(
                root,
                {
                    "diamond.py": b"import left, right\n",
                    "left.py": b"import leaf\n",
                    "right.py": b"import leaf\n",
                    "leaf.py": b"",
                    "self_loop.py": b"import self_loop\n",
                    "mutual_a.py": b"import mutual_b\n",
                    "mutual_b.py": b"import mutual_a\n",
                },
            )
            graph = project_cycles(expected_sources(root, manifest, module_prerequisites=True))
            self.assertEqual(graph["occurrences"], 7)
            self.assertEqual(graph["edge_witnesses"], 7)
            self.assertEqual(graph["primary"], graph["possible"])
            self.assertEqual(
                named_edges(graph, "primary"),
                {
                    ("diamond", "left"),
                    ("diamond", "right"),
                    ("left", "leaf"),
                    ("right", "leaf"),
                    ("self_loop", "self_loop"),
                    ("mutual_a", "mutual_b"),
                    ("mutual_b", "mutual_a"),
                },
            )
            self.assertEqual(
                named_cycles(graph, "primary"), [("mutual_a", "mutual_b"), ("self_loop",)]
            )
            self.assertEqual(len(graph["primary"]["components"]), 6)
            self.assertTrue(all(row["coverage"] == "qualified" for row in graph["vertices"]))

    def test_conditional_back_edge_and_unknown_source_coverage(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            manifest = fixture(
                root,
                {
                    "reader.py": b"from pkg import child, missing\n",
                    "pkg/__init__.py": b"",
                    "pkg/child.py": b"import reader, pkg, pkg.peer\n",
                    "pkg/peer.py": b"",
                    "blocked.py": b"import hidden\n",
                    "hidden.py": b"import blocked, other.__init__\n",
                    "hidden.so": b"",
                    "other/__init__.py": b"",
                    "alias_reader.py": b"import pkg.__init__\n",
                    "explicit_missing.py": b"import pkg.not_there\n",
                    "star.py": b"from pkg import *\n",
                    "namespace_reader.py": b"import namespace\n",
                    "namespace/data.txt": b"",
                },
            )
            sources = expected_sources(root, manifest, module_prerequisites=True)
            graph = project_cycles(sources)
            self.assertEqual(named_cycles(graph, "primary"), [])
            self.assertEqual(named_cycles(graph, "possible"), [("pkg.child", "reader")])
            primary = {
                ("reader", "pkg"),
                ("pkg.child", "reader"),
                ("pkg.child", "pkg"),
                ("pkg.child", "pkg.peer"),
                ("alias_reader", "pkg"),
                ("alias_reader", "pkg.__init__"),
                ("explicit_missing", "pkg"),
                ("star", "pkg"),
            }
            self.assertEqual(named_edges(graph, "primary"), primary)
            self.assertEqual(
                named_edges(graph, "possible"), primary | {("reader", "pkg.child")}
            )
            self.assertEqual(graph["occurrences"], 14)
            self.assertEqual(graph["edge_witnesses"], 13)
            vertices = {vertex["name"]: vertex for vertex in graph["vertices"]}
            self.assertNotIn("hidden", vertices)
            self.assertNotIn("namespace", vertices)
            self.assertNotIn("other.__init__", vertices)
            self.assertEqual(vertices["namespace_reader"]["coverage"], "qualified")
            self.assertEqual(vertices["reader"]["coverage"], "qualified")
            for name in ("blocked", "explicit_missing", "star"):
                self.assertEqual(vertices[name]["coverage"], "incomplete")
            self.assertEqual(vertices["pkg.__init__"]["coverage"], "unavailable")
            self.assertEqual(
                vertices["pkg.__init__"]["file_key"], vertices["pkg"]["file_key"]
            )

    def test_stream_refuses_corruption_and_partial_attestations(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "capture"
            manifest = fixture(root, {"a.py": b"import b\n", "b.py": b"import a\n"})
            sources = expected_sources(root, manifest, module_prerequisites=True)
            graph = project_cycles(sources)
            rows = runner_rows(manifest, sources)
            cycle = {"record": "cycles", "graph": graph}
            combined = [*rows[:-1], cycle, rows[-1]]
            raw = stream(combined)
            self.assertEqual(qualify_cycle_stream(raw, manifest, sources)["graph"], graph)

            malformed = [
                raw[:-1],
                stream(rows),
                stream([*rows, cycle]),
                stream([*rows[:-1], cycle, cycle, rows[-1]]),
                stream(combined[1:]),
                stream(combined[:-3] + combined[-2:]),
                raw.replace(b'"occurrences":2', b'"occurrences":2,"occurrences":2'),
            ]
            for key, value in [
                ("occurrences", True),
                ("edge_witnesses", 0),
                ("vertices", graph["vertices"][::-1]),
                ("primary", graph["primary"] | {"edges": [[0, 1]]}),
                ("possible", graph["possible"] | {"components": []}),
            ]:
                corrupt = cycle | {"graph": graph | {key: value}}
                malformed.append(stream([*rows[:-1], corrupt, rows[-1]]))
            changed = copy.deepcopy(combined)
            source = next(row for row in changed if row.get("file") == "src/a.py")
            source["lookups"][0]["destination"]["name"] = "a"
            malformed.append(stream(changed))
            for index, corrupt in enumerate(malformed):
                with self.subTest(index=index), self.assertRaises(ValueError):
                    qualify_cycle_stream(corrupt, manifest, sources)


if __name__ == "__main__":
    if sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        raise SystemExit("tests require CPython 3.12.13")
    unittest.main()

"""Controls for exact whole-stream qualification of imported base edges."""

from __future__ import annotations

import codecs
import copy
import sys
import unittest
from pathlib import Path, PurePosixPath
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from qualify_captured_python_cross_file_graph import (
    HEADER,
    expected_baseline,
    qualify_pair,
    qualify_stream,
    with_authored_links,
)
from qualify_captured_python_module_inventory import canonical, digest, file_key

READER = (
    codecs.BOM_UTF8
    + (
        "from .target import Café as Bäse\r\n"
        "class Local: pass\r\n"
        "class Child(Bäse, Local, Unknown): pass\r\n"
        "class Outer:\r\n"
        "    class Nested(Bäse): pass\r\n"
    ).encode()
)
TARGET = "# Café\nclass Café: pass\nclass Other: pass\n".encode()
READER_PATH = PurePosixPath("src/pkg/reader.py")
TARGET_PATH = PurePosixPath("src/pkg/target.py")
READER_KEY = file_key(READER_PATH)
TARGET_KEY = file_key(TARGET_PATH)
OWNER = READER.index(b"class Child")
BASE_START = READER.index(b"Child(") + len(b"Child(")
BASE_END = BASE_START + len("Bäse".encode())
TARGET_START = TARGET.index(b"class ")
ORIGIN = f"e:{READER_KEY}:{OWNER}"
DESTINATION = f"e:{TARGET_KEY}:{TARGET_START}"
CAPTURE = Path("synthetic")
PROJECTION = {
    "files": [
        {
            "file": READER_PATH.as_posix(),
            "bases": [
                {
                    "outcome": "linked",
                    "class_start": OWNER,
                    "base_ordinal": 0,
                    "span": [BASE_START, BASE_END],
                    "target": {
                        "file": TARGET_PATH.as_posix(),
                        "file_key": TARGET_KEY,
                        "class_start": TARGET_START,
                    },
                }
            ],
        }
    ]
}
SOURCES = {
    READER_PATH: READER,
    TARGET_PATH: TARGET,
}
MANIFEST = {
    "import_root": "src",
    "entries": [
        {"kind": "directory", "path": ""},
        {"kind": "directory", "path": "pkg"},
        {"kind": "directory", "path": "data"},
        {"kind": "file", "path": "data/marker.txt"},
        *(
            {
                "kind": "file",
                "path": path.relative_to("src").as_posix(),
                "original_sha256": digest(source),
            }
            for path, source in SOURCES.items()
        ),
    ],
}


def fixture():
    def source(path):
        return SOURCES[PurePosixPath(path.relative_to(CAPTURE))]

    with patch.object(Path, "read_bytes", source):
        return expected_baseline(CAPTURE, MANIFEST)


def records(nodes, edges):
    return [
        HEADER,
        *({"record": "node", "node": row} for row in nodes.values()),
        *({"record": "edge", "edge": row} for row in edges.values()),
        {
            "record": "summary",
            "summary": {
                "nodes": len(nodes),
                "edges": len(edges),
                "complete": True,
                "coverage": {
                    "unread_files": 0,
                    "unsupported_files": 0,
                    "truncated_files": 0,
                    "capped_files": 0,
                    "unreliable_files": 0,
                },
            },
        },
    ]


def encode(rows):
    return "".join(canonical(row) + "\n" for row in rows).encode()


class CapturedCrossFileGraphTests(unittest.TestCase):
    def test_authored_cross_file_edge_and_same_file_outcomes(self):
        nodes, baseline, classes, files = fixture()
        linked, links = with_authored_links(nodes, baseline, PROJECTION)

        self.assertEqual((classes, files, len(nodes), len(baseline)), (5, 2, 12, 3))
        marker = nodes[file_key(PurePosixPath("src/data/marker.txt"))]
        self.assertNotIn("coverage", marker)
        self.assertEqual(READER[BASE_START:BASE_END].decode(), "Bäse")
        self.assertEqual(baseline[ORIGIN, 0]["binding_outcome"], "no_prior_class")
        self.assertEqual(linked[ORIGIN, 0]["to"], DESTINATION)
        self.assertEqual(linked[ORIGIN, 0]["runtime_availability"], "unassessed")
        self.assertEqual(linked[ORIGIN, 0]["text"], "Bäse")
        self.assertEqual(links[0]["base_span"], [BASE_START, BASE_END])
        self.assertEqual(linked[ORIGIN, 1], baseline[ORIGIN, 1])
        self.assertEqual(linked[ORIGIN, 1]["binding_outcome"], "authored_class")
        self.assertEqual(linked[ORIGIN, 2], baseline[ORIGIN, 2])
        self.assertEqual(linked[ORIGIN, 2]["resolution"], "unresolved")

        with patch.object(Path, "read_bytes", lambda path: SOURCES[path.relative_to(CAPTURE)]):
            result = qualify_pair(
                CAPTURE,
                MANIFEST,
                PROJECTION,
                encode(records(nodes, baseline)),
                encode(records(nodes, linked)),
            )
        self.assertEqual(result["summary"]["cross_file_edges"], 1)
        self.assertEqual(result["summary"]["resolved_edges"], 2)

    def test_rejects_changed_binding_span_or_endpoint(self):
        nodes, baseline, *_ = fixture()
        alternate = f"e:{TARGET_KEY}:{TARGET.index(b'class Other')}"
        for mutation in (
            {"base_ordinal": 1},
            {"span": [BASE_START + 1, BASE_END]},
            {
                "target": {
                    "file": READER_PATH.as_posix(),
                    "file_key": READER_KEY,
                    "class_start": OWNER,
                }
            },
            {
                "target": {
                    "file": TARGET_PATH.as_posix(),
                    "file_key": TARGET_KEY,
                    "class_start": 999,
                }
            },
            {
                "target": {
                    "file": READER_PATH.as_posix(),
                    "file_key": TARGET_KEY,
                    "class_start": TARGET_START,
                }
            },
        ):
            with self.subTest(mutation=mutation):
                projection = copy.deepcopy(PROJECTION)
                projection["files"][0]["bases"][0].update(mutation)
                with self.assertRaises(ValueError):
                    with_authored_links(nodes, baseline, projection)
        linked, _ = with_authored_links(nodes, baseline, PROJECTION)
        self.assertIn(alternate, nodes)
        stale = linked[ORIGIN, 0]
        for mutation in (
            {"to": alternate},
            {"runtime_availability": "available"},
            {"base_ordinal": True},
            {"text": "Base"},
            {"start": BASE_START + 1},
        ):
            with self.subTest(mutation=mutation):
                changed = linked | {(ORIGIN, 0): stale | mutation}
                with self.assertRaises(ValueError):
                    qualify_stream(encode(records(nodes, changed)), nodes, linked)

    def test_rejects_duplicate_or_partial_records(self):
        nodes, baseline, *_ = fixture()
        linked, _ = with_authored_links(nodes, baseline, PROJECTION)
        raw = encode(records(nodes, linked))
        invalid = (
            raw.removesuffix(b"\n"),
            raw + b"{}\n",
            raw.replace(b'"record":"edge"', b'"record":"edge","record":"edge"', 1),
            raw.replace(b'"runtime_availability":"unassessed",', b"", 1),
        )
        for changed in invalid:
            with self.subTest(changed=len(changed)), self.assertRaises(ValueError):
                qualify_stream(changed, nodes, linked)

    def test_pair_rejects_reordered_edges(self):
        nodes, baseline, *_ = fixture()
        linked, _ = with_authored_links(nodes, baseline, PROJECTION)
        changed = dict(reversed(linked.items()))
        with (
            patch.object(Path, "read_bytes", lambda path: SOURCES[path.relative_to(CAPTURE)]),
            self.assertRaisesRegex(ValueError, "record order"),
        ):
            qualify_pair(
                CAPTURE,
                MANIFEST,
                PROJECTION,
                encode(records(nodes, baseline)),
                encode(records(nodes, changed)),
            )


if __name__ == "__main__":
    unittest.main()

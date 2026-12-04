"""Check that a rejected diagnostic graph never appears at its final path."""

from __future__ import annotations

import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from graph_verify import GraphError, verify_json_lines
from replay_native_graph_qa import node, write_graph


class DiagnosticGraphTest(unittest.TestCase):
    def test_invalid_graph_is_not_published(self):
        # This test process and this file stand in for a byte-identified probe and
        # source. Only the returned projection is injected.
        source = Path(__file__).resolve()
        probe = Path(sys.executable)
        raw = source.read_bytes()
        exact = {
            "nativeFacts": 1,
            "matched": 1,
            "missing": [],
            "extra": [],
            "metadataDisagreements": [],
            "orderMismatch": False,
        }
        receipt = json.dumps(
            {
                "language": "javascript",
                "candidate": {"executableSha256": hashlib.sha256(probe.read_bytes()).hexdigest()},
                "authoredEntityComparison": {"summary": {"exactCompleteFiles": 1}},
                "writtenImportComparison": {"summary": {"exactCompleteFiles": 1}},
                "cases": [
                    {
                        "source": source.name,
                        "bytes": len(raw),
                        "sha256": hashlib.sha256(raw).hexdigest(),
                        "complete": True,
                        "authoredEntities": exact,
                        "imports": exact,
                    }
                ],
            }
        ).encode()

        def project(owner):
            def facts(_probe, _raw, _name, file, producer):
                return [node(file, producer, "class", "Example", 1, 2, owner)], [(0, 1)]

            return facts

        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "graph.jsonl"
            with (
                patch("replay_native_graph_qa.javascript_facts", side_effect=project(9000)),
                self.assertRaises(GraphError),
            ):
                write_graph(output, probe, source.parent, receipt, None)
            self.assertFalse(output.exists())
            with patch("replay_native_graph_qa.javascript_facts", side_effect=project(None)):
                self.assertEqual(
                    write_graph(output, probe, source.parent, receipt, None),
                    {
                        "files": 1,
                        "nodes": 3,
                        "written_import_edges": 1,
                    },
                )
            with output.open() as graph:
                self.assertTrue(verify_json_lines(graph))


if __name__ == "__main__":
    unittest.main()

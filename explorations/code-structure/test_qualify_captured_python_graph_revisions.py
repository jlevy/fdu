"""Verify the independent Python revision comparator rejects stale graph evidence."""

import copy
import importlib.util
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from qualify_captured_python_graph_revisions import (
    BASE,
    CHILD,
    PHASES,
    expected_phase,
    qualify_revisions,
    validate_export_shapes,
)
from qualify_captured_python_module_inventory import digest
from test_qualify_captured_python_cross_file_graph import encode, records


def revisions():
    result = []
    for phase, (sources, reads) in PHASES.items():
        outcome, nodes, edges = expected_phase(sources)
        result.append(
            {
                "phase": phase,
                "source_reads": list(reads),
                "authored_outcome": outcome,
                "graph": records(nodes, edges),
            }
        )
    return result


def native_exports(runs):
    exports = {}
    for run in runs:
        rows = run["graph"]
        document = {
            "schema": rows[0]["schema"],
            "inventory": rows[0]["inventory"],
            "nodes": [row["node"] for row in rows if row["record"] == "node"],
            "edges": [row["edge"] for row in rows if row["record"] == "edge"],
            "summary": rows[-1]["summary"],
        }
        exports[run["phase"]] = ((json.dumps(document, indent=2) + "\n").encode(), encode(rows))
    return exports


def qualify_rows(rows):
    return qualify_revisions(encode(rows), native_exports(rows))


class GraphRevisionTests(unittest.TestCase):
    def test_expected_graphs_and_read_denominators(self):
        rows = revisions()
        exports = native_exports(rows)
        summary = qualify_revisions(encode(rows), exports)
        self.assertEqual(
            [len(row["source_reads"]) for row in summary.values()], [3, 0, 1, 0, 0]
        )
        self.assertEqual([row["nodes"] for row in summary.values()], [8, 8, 8, 6, 8])
        self.assertEqual(
            summary["cold"]["graph_sha256"], summary["frozen"]["graph_sha256"]
        )
        self.assertEqual(summary["edited"]["authored_outcome"], "no_unique_source_class")
        self.assertEqual(summary["deleted"]["authored_outcome"], "missing_local")
        for row in rows[2:4]:
            edge = row["graph"][-2]["edge"]
            self.assertEqual(edge["resolution"], "unresolved")
            self.assertEqual(edge["binding_outcome"], row["authored_outcome"])
            self.assertEqual(edge["runtime_availability"], "unassessed")
            self.assertNotIn("to", edge)
        self.assertEqual([row["source_files"] for row in summary.values()], [3, 3, 3, 2, 3])
        for phase, (document, jsonl) in exports.items():
            self.assertEqual(summary[phase]["document_sha256"], digest(document))
            self.assertEqual(summary[phase]["jsonl_sha256"], digest(jsonl))
            self.assertEqual(summary[phase]["coverage"]["unsupported_files"], 0)

    def test_same_anchor_cannot_accept_the_old_link(self):
        rows = revisions()
        cold, _, edited, _, _ = rows
        old_edge = cold["graph"][-2]["edge"]
        target_key = old_edge["to"]
        [replacement] = [
            row["node"]
            for row in edited["graph"]
            if row.get("node", {}).get("key") == target_key
        ]
        self.assertEqual(replacement["name"], "Replacement")
        edited["graph"][-2]["edge"] = copy.deepcopy(old_edge)
        with self.assertRaisesRegex(ValueError, "graph edge differs"):
            qualify_rows(rows)

    def test_rejects_old_refusal_even_when_the_source_occurrence_survives(self):
        rows = revisions()
        edited, deleted = rows[2:4]
        deleted["graph"][-2]["edge"] = copy.deepcopy(edited["graph"][-2]["edge"])
        with self.assertRaisesRegex(ValueError, "graph edge differs"):
            qualify_rows(rows)

    def test_refuses_reread_wrong_order_and_false_frozen_generation(self):
        rows = revisions()
        rows[2]["source_reads"] = [BASE, CHILD]
        with self.assertRaisesRegex(ValueError, "retained reads"):
            qualify_rows(rows)
        rows = revisions()
        rows[0], rows[1] = rows[1], rows[0]
        with self.assertRaisesRegex(ValueError, "reordered"):
            qualify_rows(rows)
        rows = revisions()
        rows[-1]["graph"] = rows[2]["graph"]
        with self.assertRaisesRegex(ValueError, "graph node differs"):
            qualify_rows(rows)


    def test_rejects_missing_literal_exports_and_forged_receipt(self):
        rows = revisions()
        exports = native_exports(rows)
        with self.assertRaisesRegex(ValueError, "cover every revision phase"):
            qualify_revisions(encode(rows), {p: value for p, value in exports.items() if p != "warm"})
        rows[0]["graph"] = rows[2]["graph"]
        with self.assertRaisesRegex(ValueError, "differs from the revision receipt"):
            qualify_revisions(encode(rows), exports)

    def test_rejects_formally_valid_document_with_reordered_records(self):
        rows = revisions()
        exports = native_exports(rows)
        document, jsonl = exports["edited"]
        value = json.loads(document)
        value["nodes"][1], value["nodes"][2] = value["nodes"][2], value["nodes"][1]
        exports["edited"] = (json.dumps(value).encode(), jsonl)
        with self.assertRaisesRegex(ValueError, "document differs from the ordered stream"):
            qualify_revisions(encode(rows), exports)

    def test_warm_capture_requires_same_native_bytes(self):
        rows = revisions()
        exports = native_exports(rows)
        document, jsonl = exports["warm"]
        for replacement in [(b" " + document, jsonl), (document, b" " + jsonl)]:
            exports["warm"] = replacement
            with self.assertRaisesRegex(ValueError, "unchanged capture native bytes differ"):
                qualify_revisions(encode(rows), exports)

    @unittest.skipUnless(
        importlib.util.find_spec("jsonschema") is not None, "requires the locked schema validator"
    )
    def test_compiled_document_and_record_schema_roots(self):
        exports = native_exports(revisions())
        validate_export_shapes(exports)
        document, jsonl = exports["cold"]
        value = json.loads(document)
        value["inventory"]["roots"][0]["label"] = 1
        exports["cold"] = (json.dumps(value).encode(), jsonl)
        with self.assertRaisesRegex(ValueError, r"cold\.json:"):
            validate_export_shapes(exports)
        header, *rows = jsonl.splitlines()
        value = json.loads(header)
        value["inventory"]["roots"][0]["label"] = 1
        exports["cold"] = (document, b"\n".join([json.dumps(value).encode(), *rows]) + b"\n")
        with self.assertRaisesRegex(ValueError, r"cold\.jsonl:1:"):
            validate_export_shapes(exports)


if __name__ == "__main__":
    unittest.main()

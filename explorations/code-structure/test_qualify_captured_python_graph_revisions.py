"""Verify the independent Python revision comparator rejects stale graph evidence."""

import copy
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
)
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


class GraphRevisionTests(unittest.TestCase):
    def test_expected_graphs_and_read_denominators(self):
        summary = qualify_revisions(encode(revisions()))
        self.assertEqual(
            [len(row["source_reads"]) for row in summary.values()], [3, 0, 1, 0, 0]
        )
        self.assertEqual([row["nodes"] for row in summary.values()], [8, 8, 8, 6, 8])
        self.assertEqual(
            summary["cold"]["graph_sha256"], summary["frozen"]["graph_sha256"]
        )
        self.assertEqual(summary["edited"]["authored_outcome"], "no_unique_source_class")
        self.assertEqual(summary["deleted"]["authored_outcome"], "missing_local")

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
            qualify_revisions(encode(rows))

    def test_refuses_reread_wrong_order_and_false_frozen_generation(self):
        rows = revisions()
        rows[2]["source_reads"] = [BASE, CHILD]
        with self.assertRaisesRegex(ValueError, "retained reads"):
            qualify_revisions(encode(rows))
        rows = revisions()
        rows[0], rows[1] = rows[1], rows[0]
        with self.assertRaisesRegex(ValueError, "reordered"):
            qualify_revisions(encode(rows))
        rows = revisions()
        rows[-1]["graph"] = rows[2]["graph"]
        with self.assertRaisesRegex(ValueError, "graph node differs"):
            qualify_revisions(encode(rows))


if __name__ == "__main__":
    unittest.main()

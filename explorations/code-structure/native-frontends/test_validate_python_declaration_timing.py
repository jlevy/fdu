"""Exercise refusal checks against the committed Python timing receipt."""

from __future__ import annotations

import copy
import sys
import unittest
from dataclasses import fields
from importlib import import_module
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
timing = import_module("validate-python-declaration-timing")
PILOT = (
    HERE.parents[2]
    / "docs/project/research/evidence/code-structure-benchmark-pilots-2026-12-04"
    / "python-fdu-paired-preserved-328.json"
)


class TimingReceiptTests(unittest.TestCase):
    def setUp(self) -> None:
        self.real_receipt = timing.json_document(PILOT.read_bytes())

    def test_raw_smoke_pairs_are_exploratory_only(self) -> None:
        runs, request_bytes, response_bytes = timing.check_measurements(self.real_receipt)
        self.assertEqual(runs, 2)
        self.assertEqual(request_bytes, self.real_receipt["warmups"]["ruff"]["request_bytes"])
        self.assertEqual(response_bytes, self.real_receipt["warmups"]["ruff"]["response_bytes"])
        eligibility = next(
            field for field in fields(timing.TimingPreflight) if field.name == "eligibility"
        )
        self.assertEqual(eligibility.default, "exploratory-only")
        self.assertFalse(eligibility.init)

    def test_timing_only_records_cannot_substitute_for_qualification(self) -> None:
        pairs_only = {"pairs": self.real_receipt["pairs"]}
        with self.assertRaisesRegex(ValueError, "schema"):
            timing.check_measurements(pairs_only)
        for field in ("source_manifest_sha256", "input_sha256", "facts_sha256", "executables_sha256"):
            with self.subTest(field=field):
                expected = {field: self.real_receipt[field]}
                for changed in (
                    {key: value for key, value in self.real_receipt.items() if key != field},
                    {**self.real_receipt, field: "0" * 64},
                ):
                    with self.assertRaisesRegex(ValueError, field):
                        timing.match_fields(changed, expected)

    def test_inequivalent_or_invalid_samples_are_refused(self) -> None:
        bad_scope = {**self.real_receipt, "scope": "native-syntax-parser-only"}
        with self.assertRaisesRegex(ValueError, "scope"):
            timing.check_measurements(bad_scope)

        bad_order = copy.deepcopy(self.real_receipt)
        bad_order["pairs"][1]["order"] = bad_order["pairs"][0]["order"]
        with self.assertRaisesRegex(ValueError, "does not alternate"):
            timing.check_measurements(bad_order)

        bad_sample = copy.deepcopy(self.real_receipt)
        bad_sample["pairs"][0]["timings"]["ruff"]["wall_ns"] = 0
        with self.assertRaisesRegex(ValueError, "invalid timed arm metrics"):
            timing.check_measurements(bad_sample)

        marked_invalid = copy.deepcopy(self.real_receipt)
        marked_invalid["pairs"][0]["valid"] = False
        with self.assertRaisesRegex(ValueError, "invalid raw timing pair fields"):
            timing.check_measurements(marked_invalid)

        mismatched_input = copy.deepcopy(self.real_receipt)
        mismatched_input["warmups"]["ruff"]["request_bytes"] += 1
        for pair in mismatched_input["pairs"]:
            pair["timings"]["ruff"]["request_bytes"] += 1
        with self.assertRaisesRegex(ValueError, "different framed inputs"):
            timing.check_measurements(mismatched_input)

    def test_response_transport_matches_independent_projected_replies(self) -> None:
        forged = copy.deepcopy(self.real_receipt)
        forged["warmups"]["ruff"]["response_bytes"] = 1
        for pair in forged["pairs"]:
            pair["timings"]["ruff"]["response_bytes"] = 1
        with self.assertRaisesRegex(ValueError, "different framed outputs"):
            timing.check_measurements(forged)

        records = [[], [{"kind": "class", "name": "Café"}]]
        encoded = [
            b'{"status":"complete","id":0,"payload":[]}',
            '{"status":"complete","id":1,"payload":[{"kind":"class","name":"Café"}]}'.encode(),
        ]
        timing.check_response_bytes(sum(4 + len(reply) for reply in encoded), records)
        with self.assertRaisesRegex(ValueError, "differs from qualified output"):
            timing.check_response_bytes(1, records)

    def test_receipt_parser_refuses_duplicate_fields(self) -> None:
        with self.assertRaisesRegex(ValueError, "duplicate JSON field"):
            timing.json_document(b'{"pairs":[],"pairs":[]}')


if __name__ == "__main__":
    unittest.main()

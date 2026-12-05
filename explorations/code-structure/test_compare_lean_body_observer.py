"""Check strict qualification against complete, reordered Lean observer records."""

import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import compare_lean_body_observer as observer
from compare_lean_body_observer import compare, require_exact


class ObserverComparisonTest(unittest.TestCase):
    def test_complete_records_must_preserve_source_order(self):
        name = "control.lean"
        source = b"def a := 1\ndef b := 2\n"
        records = [("definition", 4, 5, "a"), ("definition", 15, 16, "b")]
        sources, reference = {name: source}, {name: records}
        candidate = {name: {"complete": True, "stop": None, "records": records}}
        require_exact(compare(sources, reference, candidate))

        candidate[name]["records"] = list(reversed(records))
        reordered = compare(sources, reference, candidate)
        self.assertEqual(reordered["summary"]["matched"], 2)
        self.assertEqual(reordered["summary"]["order_mismatches"], 1)
        self.assertEqual(reordered["summary"]["missing"], 0)
        self.assertEqual(reordered["summary"]["extra"], 0)
        with self.assertRaisesRegex(ValueError, "does not match the full native corpus"):
            require_exact(reordered)

    def test_input_drift_cannot_publish_a_qualification_report(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            source = root / "control.lean"
            receipt = root / "reference.json"
            executable = root / "fdu-test"
            output = root / "results"
            raw = b"def a := 1\n"
            replay = "lean-body\tfile\tcontrol.lean\t11\ttrue\nlean-body\tdeclaration\tDefinition\t4\t5\n"
            args = [
                "compare_lean_body_observer",
                "--source-root",
                str(root),
                "--native-report",
                str(receipt),
                "--fdu-test",
                str(executable),
                "--fdu-commit",
                "0" * 40,
                "--output-dir",
                str(output),
            ]
            inputs = {source: raw, receipt: b"{}", executable: b"binary"}
            reference = {source.name: [("definition", 4, 5, "a")]}
            for changed in inputs:
                with self.subTest(changed=changed.name):
                    for file, contents in inputs.items():
                        file.write_bytes(contents)

                    def run(*_args, target=changed, **_kwargs):
                        target.write_bytes(b"changed")
                        return SimpleNamespace(stdout=replay)

                    with (
                        patch.object(sys, "argv", args),
                        patch.object(
                            observer,
                            "load_reference",
                            return_value=({}, {source.name: raw}, reference),
                        ),
                        patch.object(observer.subprocess, "run", side_effect=run),
                        self.assertRaisesRegex(ValueError, "changed during replay"),
                    ):
                        observer.main()
                    self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()

"""Check full production replay comparison, framing, and visible failure evidence."""

from __future__ import annotations

import copy
import hashlib
import io
import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_explicit_python_graph_corpus import (
    CONTROL_SOURCES,
    CONTROL_STATUS,
    PRODUCER,
    TEST,
    declaration_diff,
    executable_artifact,
    run_request,
    validate_capture,
    validate_controls,
)
from compare_explicit_python_graph_wire_corpus import writer_accounting
from compare_python_corpus import native


def stream(rows):
    return io.StringIO("".join(json.dumps(row) + "\n" for row in rows))


class ExplicitWireAccountingTest(unittest.TestCase):
    def setUp(self):
        self.admitted = {"pkg/x.py": b"x\n"}
        self.limits = {"retained_bytes": 1024}
        self.totals = {
            "producer": PRODUCER,
            "files": 2,
            "prepared": 1,
            "refused": 1,
            "inapplicable": 0,
            "bytes_read": 2,
            "declarations": 1,
        }
        self.report = {
            **self.totals,
            "snapshot": "fdu-capture-fixture",
            "record": "summary",
            "version": 1,
            "options": 0,
            "worker_starts": 1,
            "row_bytes": 32,
            "retained_bytes": 50,
            "limits": self.limits,
        }
        self.producer = {"id": PRODUCER, "version": 1, "options_fingerprint": 0}
        self.coverage = {
            **self.totals,
            "unit": "python-declarations",
            "complete": False,
            "admitted_bytes": 50,
        }
        self.document = {
            "inventory": {"snapshot": self.report["snapshot"], "producers": [self.producer]},
            "summary": {"coverage": {"units": [self.coverage]}},
        }

    def compare(self):
        return writer_accounting(self.document, self.report, self.admitted, 1, 1, self.limits)

    def test_distinguishes_report_and_wire_charge_from_the_refused_file(self):
        self.assertEqual(self.compare(), [])
        self.report["retained_bytes"] = self.coverage["admitted_bytes"] = 0
        self.assertEqual(
            [row["error"] for row in self.compare()],
            ["writer identity or workload totals differ", "wire coverage accounting differs"],
        )

    def test_requires_the_selected_identity_in_each_channel(self):
        for key, value in (("id", "unselected"), ("version", True), ("options_fingerprint", 999)):
            with (
                self.subTest(key=key, value=value),
                patch.dict(self.producer, {key: value}),
                self.assertRaisesRegex(ValueError, "selected Ruff declaration producer"),
            ):
                self.compare()
        for key, value in (("producer", "unselected"), ("version", True), ("options", 999)):
            with self.subTest(key=key, value=value), patch.dict(self.report, {key: value}):
                self.assertEqual(
                    self.compare()[0]["error"], "writer identity or workload totals differ"
                )

    def test_refuses_forged_row_size_or_over_budget_charge(self):
        for row_bytes in (0, -1, False, 1.0, 1024):
            with (
                self.subTest(row_bytes=row_bytes),
                patch.dict(self.report, row_bytes=row_bytes),
                self.assertRaisesRegex(ValueError, "invalid declaration row size"),
            ):
                self.compare()


class ExplicitCorpusTest(unittest.TestCase):
    def setUp(self):
        self.originals = {
            "a.py": b"def outer():\n    def inner(): pass\n    return inner\n",
            "a/z.py": "\ufeffclass Café:\r\n    async def \u212a(self): pass\r\n".encode(),
            "empty.py": b"",
            "notes.py": b"# no declarations\n",
        }
        self.limits = {
            "source_bytes": 2 * 1024 * 1024,
            "declarations": 32768,
            "retained_bytes": 8 * 1024 * 1024,
            "retained_files": 4,
            "retained_declarations": 16,
        }
        self.records, pins = [], []
        for name in sorted(
            self.originals,
            key=lambda name: tuple(os.fsencode(part) for part in Path(name).parts),
        ):
            source = self.originals[name]
            rows, error, count = native(source, name)
            self.assertIsNone(error)
            digest = hashlib.sha256(source).hexdigest()
            pins.append(
                {
                    "path": name,
                    "bytes": len(source),
                    "sha256": digest,
                    "git_blob": "a" * 40,
                    "native_records": count,
                }
            )
            self.records.append(
                {
                    "record": "file",
                    "file": name,
                    "file_key": "f:r0:u:" + os.fsencode(Path(name)).hex(),
                    "root": "r0",
                    "report_position": 0,
                    "snapshot": "fdu-capture-fixture",
                    "entry": "opaque fixture entry",
                    "revision": 0,
                    "fingerprint": {"size": len(source)},
                    "producer": PRODUCER,
                    "version": 1,
                    "options": 0,
                    "source_sha256": digest,
                    "expected_source_sha256": digest,
                    "source_matches_original": True,
                    "status": "prepared",
                    "bytes": len(source),
                    "declarations": json.loads(json.dumps(rows)),
                }
            )
        self.receipt = {"source_manifest_sha256": "f" * 64, "files": pins}
        self.header = {
            "record": "header",
            "schema": "fdu.explicit-python-preparation-proof/1",
            "mode": "metadata",
            "snapshot": "fdu-capture-fixture",
            "metric_cache_ready": False,
            "source_manifest_sha256": "f" * 64,
            "limits": self.limits,
        }
        count = sum(row["native_records"] for row in pins)
        self.summary = {
            "record": "summary",
            "snapshot": self.header["snapshot"],
            "files": 4,
            "prepared": 4,
            "inapplicable": 0,
            "refused": 0,
            "bytes_read": sum(map(len, self.originals.values())),
            "declarations": count,
            "row_bytes": 32,
            "retained_bytes": sum(map(len, self.originals.values()))
            + count * 32
            + sum(2 * len(os.fsencode(Path(name))) for name in self.originals),
            "worker_starts": 1,
            "all_source_bytes_match": True,
            "metric_report_preserved": True,
            "metric_cache_ready_before": False,
            "metric_cache_ready_after": False,
            "metadata_store_absent": True,
            "producer": PRODUCER,
            "version": 1,
            "options": 0,
            "limits": self.limits,
        }

    def validate(self, records=None, header=None, summary=None):
        return validate_capture(
            stream(
                [
                    self.header if header is None else header,
                    *(self.records if records is None else records),
                    self.summary if summary is None else summary,
                ]
            ),
            self.receipt,
            self.originals,
            "metadata",
            self.limits,
        )

    def test_complete_ordered_owners_unicode_bom_crlf_and_empty_sources(self):
        result = self.validate()
        self.assertTrue(result["exact"], result)
        self.assertEqual(result["empty_sources"], 1)
        self.assertEqual(result["zero_declaration_files"], 2)
        self.assertEqual(
            [row["path"] for row in result["files"]],
            ["a/z.py", "a.py", "empty.py", "notes.py"],
        )
        nested = next(row for row in self.records if row["file"] == "a.py")["declarations"]
        self.assertEqual(nested[1][2], nested[0][3])
        self.assertFalse(
            any("source" in row for row in self.records),
            "raw proof records do not duplicate source text",
        )

    def test_collect_every_changed_owner_range_name_and_missing_file(self):
        rows = copy.deepcopy(self.records)
        rows[0]["declarations"][0][1] = "wrong spelling"
        rows[1]["declarations"][1][2] = 999
        rows[1]["declarations"][0][4] -= 1
        rows.pop()
        result = self.validate(rows)
        self.assertFalse(result["exact"])
        changed = [row for row in result["files"] if not row["exact"]]
        self.assertEqual(len(changed), 2)
        self.assertEqual(
            sum(
                len(row["comparison"]["different"])
                + len(row["comparison"]["missing"])
                + len(row["comparison"]["extra"])
                for row in changed
            ),
            4,
        )
        self.assertIn({"file": "notes.py", "error": "missing file outcome"}, result["errors"])

    def test_reordering_duplicates_malformed_rows_and_false_source_attestations_fail(
        self,
    ):
        for mutate in (
            lambda rows: rows.reverse(),
            lambda rows: rows.append(copy.deepcopy(rows[0])),
            lambda rows: rows[0]["declarations"].append(["malformed"]),
            lambda rows: rows[0].update(source_matches_original=False, source_sha256=None),
            lambda rows: rows[0].update(snapshot="another capture"),
            lambda rows: rows[0].update(
                status="refused", refusal={"category": "provider", "reason": "Failed"}
            ),
        ):
            rows = copy.deepcopy(self.records)
            mutate(rows)
            self.assertFalse(self.validate(rows)["exact"])
        rows = self.records[1]["declarations"]
        diff = declaration_diff(rows, list(reversed(rows)))
        self.assertTrue(diff["order_mismatch"])
        self.assertFalse(diff["exact"])

    def test_truncated_framing_and_wrong_accounting_cannot_pass(self):
        for summary in (
            self.summary | {"files": 0},
            self.summary | {"retained_bytes": 0},
            self.summary | {"metric_cache_ready_before": True},
            self.summary | {"metric_report_preserved": False},
        ):
            self.assertFalse(self.validate(summary=summary)["exact"])
        partial = stream([self.header, *self.records]).getvalue()
        result = validate_capture(
            io.StringIO(partial), self.receipt, self.originals, "metadata", self.limits
        )
        self.assertFalse(result["exact"])
        self.assertEqual(
            len(result["files"]),
            len(self.records),
            "last visible file is still compared when the summary is absent",
        )
        result = validate_capture(
            io.StringIO(partial.rstrip("\n")),
            self.receipt,
            self.originals,
            "metadata",
            self.limits,
        )
        self.assertTrue(
            any(error.get("error") == "unterminated record" for error in result["errors"])
        )

    def test_metric_ready_path_requires_independent_readiness_and_preservation(self):
        header = self.header | {"mode": "metric-ready", "metric_cache_ready": True}
        summary = self.summary | {
            "metric_cache_ready_before": True,
            "metric_cache_ready_after": True,
            "metadata_store_absent": False,
        }
        result = validate_capture(
            stream([header, *self.records, summary]),
            self.receipt,
            self.originals,
            "metric-ready",
            self.limits,
        )
        self.assertTrue(result["exact"], result)
        summary["metric_cache_ready_before"] = False
        self.assertFalse(
            validate_capture(
                stream([header, *self.records, summary]),
                self.receipt,
                self.originals,
                "metric-ready",
                self.limits,
            )["exact"]
        )

    def control_rows(self):
        rows = [{"record": "header", "schema": "fdu.explicit-python-preparation-controls/1"}]
        for case, (status, refusal) in CONTROL_STATUS.items():
            value = {
                "record": "file",
                "case": case,
                "file": "notes.txt" if case == "non-python" else "source.py",
                "status": status,
                "snapshot": case,
                "producer": PRODUCER,
                "version": 1,
                "options": 0,
                "revision": 0,
                "expected_source_sha256": hashlib.sha256(CONTROL_SOURCES[case]).hexdigest(),
            }
            if refusal is not None:
                value["refusal"] = refusal
            if case == "empty":
                value.update(
                    declarations=[],
                    source_matches_original=True,
                    source_sha256=hashlib.sha256(b"").hexdigest(),
                )
            rows.append(value)
            expected = (
                (1, 0, 0)
                if status == "prepared"
                else (0, 0, 1)
                if status == "inapplicable"
                else (0, 1, 0)
            )
            if case == "unknown-population":
                expected = (0, 1, 1)
                rows.append(
                    {
                        "record": "file",
                        "case": case,
                        "file": ".gitignore",
                        "status": "inapplicable",
                    }
                )
            rows.append(
                {
                    "record": "case-summary",
                    "case": case,
                    "snapshot": case,
                    "files": sum(expected),
                    "prepared": expected[0],
                    "refused": expected[1],
                    "inapplicable": expected[2],
                    "bytes_read": 0,
                    "worker_starts": 0,
                }
            )
        rows.append({"record": "summary", "cases": len(CONTROL_STATUS)})
        return rows

    def test_control_proof_requires_every_typed_refusal_empty_source_and_scope_case(
        self,
    ):
        rows = self.control_rows()
        self.assertTrue(validate_controls(stream(rows))["exact"])
        changed = copy.deepcopy(rows)
        changed[1]["source_sha256"] = "f" * 64
        changed[3]["refusal"] = {"category": "provider", "reason": "Unsupported"}
        result = validate_controls(stream(changed))
        self.assertFalse(result["exact"])
        self.assertGreaterEqual(len(result["errors"]), 2)
        self.assertFalse(validate_controls(stream([*rows[:-2], rows[-1]]))["exact"])

    def test_build_messages_must_bind_exact_binary_manifest_and_target(self):
        row = {
            "reason": "compiler-artifact",
            "target": {"name": "fdu_core"},
            "executable": "/reader",
            "manifest_path": "/source/Cargo.toml",
        }
        args = ("fdu_core", Path("/reader"), Path("/source/Cargo.toml"))
        self.assertEqual(executable_artifact([row], *args), row)
        for rows in (
            [],
            [row, row],
            [row | {"manifest_path": "/other/Cargo.toml"}],
            [row | {"executable": "/other-reader"}],
            [row | {"target": {"name": "other"}}],
        ):
            with self.assertRaises(ValueError):
                executable_artifact(rows, *args)

    @patch("compare_explicit_python_graph_corpus.subprocess.run")
    def test_reader_zero_tests_and_deadline_failures_are_visible(self, run):
        run.return_value = subprocess.CompletedProcess([], 0, "0 passed", "")
        args = (
            Path("/reader"),
            Path("/probe"),
            Path("/root"),
            Path("/output"),
            Path("/pin"),
            "metadata",
            self.limits,
        )
        self.assertIsNotNone(run_request(*args)["error"])
        run.return_value.stdout = f"test {TEST} ... ok\n1 passed"
        self.assertIsNone(run_request(*args)["error"])
        run.side_effect = subprocess.TimeoutExpired(
            [], 1800, output=b"partial stdout", stderr=b"partial stderr"
        )
        result = run_request(*args)
        self.assertEqual(result["stdout"], "partial stdout")
        self.assertEqual(result["stderr"], "partial stderr")
        self.assertEqual(result["error"], "reader deadline exceeded")


if __name__ == "__main__":
    unittest.main()

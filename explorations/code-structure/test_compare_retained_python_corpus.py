"""Reject incomplete, stale, altered, or incorrectly accounted retained captures."""

from __future__ import annotations

import copy
import hashlib
import io
import json
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_python_corpus import native
from compare_retained_python_corpus import (
    PRODUCER,
    check_receipt,
    limits_for,
    qualify_capture,
)


class RetainedCorpusTest(unittest.TestCase):
    def setUp(self):
        self.records = []
        pins = []
        for name, text in [
            ("src/a.py", ""),
            ("src/café.py", "\ufeffclass Café:\r\n    async def K(self): pass\r\n"),
        ]:
            source = text.encode("utf-8")
            expected, error, count = native(source, name)
            self.assertIsNone(error)
            self.records.append(
                {
                    "record": "source",
                    "file": name,
                    "file_key": "f:r0:u:" + str(Path(name)).encode().hex(),
                    "status": "committed",
                    "source": text,
                    "bytes": len(source),
                    "declarations": expected,
                }
            )
            pins.append(
                {
                    "path": name,
                    "bytes": len(source),
                    "sha256": hashlib.sha256(source).hexdigest(),
                    "git_blob": hashlib.sha1(
                        f"blob {len(source)}\0".encode() + source, usedforsecurity=False
                    ).hexdigest(),
                    "native_records": count,
                    "matched": count,
                    "status": "exact",
                    "missing": [],
                    "extra": [],
                    "different": [],
                    "order_mismatch": False,
                }
            )
        inventory = hashlib.sha256(
            "".join(f"{r['git_blob']}\t{r['path']}\n" for r in pins).encode()
        ).hexdigest()
        count = sum(row["native_records"] for row in pins)
        size = sum(row["bytes"] for row in pins)
        self.cohort = {
            "commit": "a" * 40,
            "inventory": inventory,
            "files": len(pins),
            "declarations": count,
            "bytes": size,
        }
        self.receipt = {
            "schema": 1,
            "projection": "python-source-declarations-v1",
            "oracle": {"name": "CPython AST and tokenize", "version": "3.12.13"},
            "source_commit": self.cohort["commit"],
            "source_manifest_sha256": inventory,
            "files": pins,
            "summary": {
                "files": len(pins),
                "exact_files": len(pins),
                "native_records": count,
                "exact_records": count,
            },
        }
        self.limits = limits_for(self.cohort)
        self.summary = {
            "record": "summary",
            "files": len(pins),
            "bytes": size,
            "declarations": count,
            "retained_bytes": size
            + count * 32
            + sum(2 * len(r["path"].encode()) for r in pins),
            "row_bytes": 32,
            "worker_starts": 1,
            "metrics_preserved": True,
            "producer": PRODUCER,
            "version": 1,
            "options": 0,
            "limits": self.limits,
        }

    def qualify(self, records=None, summary=None, receipt=None):
        capture = io.StringIO(
            "".join(
                json.dumps(row) + "\n"
                for row in [
                    *(self.records if records is None else records),
                    self.summary if summary is None else summary,
                ]
            )
        )
        return qualify_capture(
            capture,
            self.receipt if receipt is None else receipt,
            self.limits,
            Path("unused"),
        )

    @patch("compare_retained_python_corpus.compare")
    def test_exact_original_ranges_owner_empty_file_and_totals(self, candidate):
        candidate.side_effect = lambda _binary, _source, expected, *_args: {
            "status": "exact",
            "matched": len(expected),
        }
        check_receipt(self.receipt, self.cohort)
        result = self.qualify()
        self.assertEqual(result["summary"], self.summary)
        self.assertEqual(candidate.call_count, 2)
        self.assertEqual(result["files"][0]["retained_declarations"], 0)
        self.assertEqual(result["files"][1]["file_key"], self.records[1]["file_key"])
        self.assertEqual(
            self.records[1]["declarations"][1][2], 3
        )  # BOM-adjusted class owner.

    @patch("compare_retained_python_corpus.compare")
    def test_refuse_missing_duplicate_reordered_source_or_changed_fact(self, candidate):
        candidate.side_effect = lambda _binary, _source, expected, *_args: {
            "status": "exact",
            "matched": len(expected),
        }
        variants = [self.records[:1], self.records * 2, list(reversed(self.records))]
        for field, value in [
            ("status", "stale"),
            ("source", "pass\n"),
            ("declarations", []),
            ("file_key", self.records[0]["file_key"]),
        ]:
            records = copy.deepcopy(self.records)
            records[1][field] = value
            variants.append(records)
        for column, value in [
            (2, None),
            (3, 0),
            (4, 1),
            (5, 0),
            (6, 1),
            (7, 1),
            (0, "function"),
            (1, "K"),
        ]:
            records = json.loads(json.dumps(self.records))
            records[1]["declarations"][1][column] = value
            variants.append(records)
        for records in variants:
            with self.subTest(records=records), self.assertRaises(ValueError):
                self.qualify(records=records)

    @patch("compare_retained_python_corpus.compare")
    def test_refuse_accounting_identity_caps_and_failed_full_source(self, candidate):
        candidate.side_effect = lambda _binary, _source, expected, *_args: {
            "status": "exact",
            "matched": len(expected),
        }
        for field, value in [
            ("retained_bytes", 0),
            ("row_bytes", True),
            ("worker_starts", 2),
            ("metrics_preserved", False),
            ("producer", "another"),
            ("version", 2),
            ("options", 1),
            ("declarations", 0),
            ("limits", {}),
            ("extra", 1),
        ]:
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.qualify(summary=self.summary | {field: value})
        candidate.side_effect = None
        candidate.return_value = {"status": "mismatch", "matched": 0}
        with self.assertRaisesRegex(ValueError, "full-source"):
            self.qualify()

    def test_refuse_unqualified_or_partial_previous_receipt(self):
        for key, value in [
            ("source_commit", "b" * 40),
            ("source_manifest_sha256", "0" * 64),
            ("projection", "python-source-imports-v1"),
            ("summary", {}),
        ]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                check_receipt(self.receipt | {key: value}, self.cohort)
        receipt = copy.deepcopy(self.receipt)
        receipt["files"][1]["different"] = ["changed range"]
        with self.assertRaises(ValueError):
            check_receipt(receipt, self.cohort)


if __name__ == "__main__":
    unittest.main()

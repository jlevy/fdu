"""Check full production replay comparison, framing, and visible failure evidence."""

from __future__ import annotations

import copy
import hashlib
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
import zipfile
from importlib.machinery import EXTENSION_SUFFIXES
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_cli_graph_corpus import check_unit, declaration_row_bytes, qualify_report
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
from compare_installed_python_graph_corpus import checked_wheel
from compare_python_corpus import native


def stream(rows):
    return io.StringIO("".join(json.dumps(row) + "\n" for row in rows))


class CliAdmissionAccountingTest(unittest.TestCase):
    @patch("compare_cli_graph_corpus.run_to_file")
    def test_cli_report_checks_size_types_against_original_bytes(self, run):
        row = {"kind": "file", "path": "a.py", "bytes": 1}
        report = {"status": {"complete": True}, "reports": [{"view": "files", "files": [row]}]}
        metadata = {"nodes": [{"kind": "file", "path": "a.py", "attrs": {"size": 1}}]}
        args = (Path("/output"), [], Path("/source"), metadata, {"a.py": b"a"})
        run.return_value = json.dumps(report).encode()
        qualify_report(*args)
        for invalid in (True, 1.0):
            row["bytes"] = invalid
            run.return_value = json.dumps(report).encode()
            with (
                self.subTest(invalid=invalid),
                self.assertRaisesRegex(ValueError, "pinned originals"),
            ):
                qualify_report(*args)

    def test_each_encoding_checks_admitted_bytes_against_the_independent_charge(self):
        sources = {"a.py": b"pass", "nested/zero.py": b""}
        facts = {"files": 3, "prepared": 2, "refused": 1, "bytes_read": 4, "declarations": 1}
        retained = 4 + 32 + 2 * (len("a.py") + len("nested/zero.py"))
        coverage = {
            **facts,
            "producer": PRODUCER,
            "unit": "python-declarations",
            "inapplicable": 0,
            "complete": False,
            "admitted_bytes": retained,
        }
        document = {
            "inventory": {"producers": [{"id": PRODUCER, "version": 1, "options_fingerprint": 0}]},
            "summary": {"coverage": {"units": [coverage]}},
        }
        check_unit(document, facts, sources, {"retained_bytes": 1000}, 32)
        for mutated in (retained + 1, facts["bytes_read"]):
            with self.subTest(mutated=mutated):
                changed = copy.deepcopy(document)
                changed["summary"]["coverage"]["units"][0]["admitted_bytes"] = mutated
                with self.assertRaisesRegex(ValueError, "admitted byte charge"):
                    check_unit(changed, facts, sources, {"retained_bytes": 1000}, 32)

    def test_rust_layout_witness_must_agree_for_both_encodings(self):
        output = {"producer": PRODUCER, "version": 1, "row_bytes": 32}
        receipt = {"schema": 1, "mode": "metadata", "encodings": [output, output.copy()]}
        self.assertEqual(declaration_row_bytes(receipt), 32)
        for bad_stride in (64, True, 0):
            with self.subTest(bad_stride=bad_stride):
                receipt["encodings"][1]["row_bytes"] = bad_stride
                with self.assertRaisesRegex(ValueError, "declaration representation"):
                    declaration_row_bytes(receipt)


class InstalledWheelIdentityTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        self.install = root / "site-packages"
        (self.install / "fdu").mkdir(parents=True)
        self.wheel = root / "candidate.whl"
        self.native = f"fdu/_native{EXTENSION_SUFFIXES[0]}"
        self.contents = {
            "fdu/__init__.py": b"package",
            "fdu/_api.py": b"api",
            "fdu/_models.py": b"models",
            "fdu/_native.pyi": b"stub",
            self.native: b"native",
        }
        self.loaded = {
            "fdu": self.install / "fdu/__init__.py",
            "fdu._api": self.install / "fdu/_api.py",
            "fdu._models": self.install / "fdu/_models.py",
            "fdu._native": self.install / self.native,
        }
        for member, contents in self.contents.items():
            (self.install / member).write_bytes(contents)
        distribution = SimpleNamespace(version="0.0.0", locate_file=self.install.joinpath)
        patcher = patch("importlib.metadata.distribution", return_value=distribution)
        patcher.start()
        self.addCleanup(patcher.stop)

    def write_archive(self, members):
        with zipfile.ZipFile(self.wheel, "w") as archive:
            for member, contents in members.items():
                archive.writestr(member, contents)

    def test_wheel_records_the_loaded_native_extension(self):
        self.write_archive(self.contents)
        receipt = checked_wheel(self.wheel, self.loaded)
        self.assertEqual(receipt["native_extension"], self.native)
        self.assertEqual(receipt["package"][self.native], hashlib.sha256(b"native").hexdigest())

    def test_stub_cannot_replace_loaded_extension_or_other_loaded_modules(self):
        for omitted in (self.native, "fdu/_api.py", "fdu/_models.py"):
            with self.subTest(omitted=omitted):
                self.write_archive(
                    {
                        member: source
                        for member, source in self.contents.items()
                        if member != omitted
                    }
                )
                with self.assertRaisesRegex(ValueError, "wheel omits loaded runtime files"):
                    checked_wheel(self.wheel, self.loaded)

    def test_changed_native_or_wrong_loaded_location_is_rejected(self):
        self.write_archive({**self.contents, self.native: b"other!"})
        with self.assertRaisesRegex(ValueError, "wheel differs"):
            checked_wheel(self.wheel, self.loaded)
        self.write_archive(self.contents)
        wrong_path = self.install.parent / Path(self.native).name
        wrong_path.write_bytes(self.contents[self.native])
        with self.assertRaisesRegex(ValueError, "runtime must come from the installed wheel"):
            checked_wheel(self.wheel, {**self.loaded, "fdu._native": wrong_path})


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
            lambda rows: rows[0].update(file=[]),
            lambda rows: rows[0].update(fingerprint=[]),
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
            name = "notes.txt" if case == "non-python" else "source.py"
            source = CONTROL_SOURCES[case]
            value = {
                "record": "file",
                "case": case,
                "file": name,
                "file_key": "f:r0:u:" + os.fsencode(name).hex(),
                "root": "r0",
                "report_position": 0,
                "status": status,
                "snapshot": "fdu-capture-" + case,
                "entry": "opaque fixture entry",
                "producer": PRODUCER,
                "version": 1,
                "options": 0,
                "revision": 0,
                "bytes": len(source),
                "fingerprint": {"size": len(source)},
                "expected_source_sha256": hashlib.sha256(source).hexdigest(),
                "declarations": [],
                "source_matches_original": False,
                "source_sha256": None,
            }
            if refusal is not None:
                value["refusal"] = refusal
            if case == "empty":
                value.update(
                    declarations=[],
                    source_matches_original=True,
                    source_sha256=hashlib.sha256(b"").hexdigest(),
                )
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
                        "file_key": "f:r0:u:" + b".gitignore".hex(),
                        "status": "inapplicable",
                        **{
                            key: value[key]
                            for key in (
                                "root",
                                "report_position",
                                "snapshot",
                                "entry",
                                "producer",
                                "version",
                                "options",
                                "revision",
                            )
                        },
                        "bytes": 5,
                        "fingerprint": {"size": 5},
                        "expected_source_sha256": None,
                        "declarations": [],
                        "source_matches_original": False,
                        "source_sha256": None,
                    }
                )
            rows.append(value)
            parser_required = case in {"empty", "syntax-refused", "retained-byte-limit"}
            rows.append(
                {
                    "record": "case-summary",
                    "case": case,
                    "snapshot": value["snapshot"],
                    "files": sum(expected),
                    "prepared": expected[0],
                    "refused": expected[1],
                    "inapplicable": expected[2],
                    "bytes_read": len(source) if parser_required else 0,
                    "worker_starts": int(parser_required),
                    "declarations": 0,
                    "retained_bytes": 18 if case == "empty" else 0,
                    "producer": PRODUCER,
                    "version": 1,
                    "options": 0,
                    "limits": {
                        "source_bytes": len(source) - 1
                        if case == "source-byte-limit"
                        else 2 * 1024 * 1024,
                        "declarations": 32768,
                        "retained_bytes": 1 if case == "retained-byte-limit" else 8 * 1024 * 1024,
                        "retained_files": 8,
                        "retained_declarations": 32768,
                    },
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

    def test_prepared_rows_cannot_also_carry_a_refusal_or_source_text(self):
        for payload in (
            {"refusal": {"category": "provider", "reason": "Failed"}},
            {"refusal": None},
            {"source": "fabricated source text"},
        ):
            with self.subTest(payload=payload):
                rows = copy.deepcopy(self.records)
                rows[0].update(payload)
                self.assertFalse(self.validate(rows)["exact"])

    def test_each_unprepared_control_rejects_each_admitted_payload_field(self):
        for case in CONTROL_STATUS:
            for payload in (
                {"declarations": [["function", "f", None, 0, 13, 4, 5, 8]]},
                {"source_matches_original": True},
                {"source_sha256": "f" * 64},
                {"source": "def f(): pass\n"},
            ):
                rows = self.control_rows()
                for row in rows:
                    if row.get("record") != "file" or row.get("case") != case:
                        continue
                    if row["status"] == "prepared":
                        continue
                    with self.subTest(case=case, file=row["file"], payload=payload):
                        changed = copy.deepcopy(rows)
                        changed[rows.index(row)].update(payload)
                        self.assertFalse(validate_controls(stream(changed))["exact"])

    def test_control_summaries_cannot_admit_refused_facts_or_wrong_retained_bytes(self):
        for case in CONTROL_STATUS:
            for field in ("declarations", "retained_bytes"):
                rows = self.control_rows()
                summary = next(
                    row
                    for row in rows
                    if row.get("case") == case and row.get("record") == "case-summary"
                )
                summary[field] += 1
                with self.subTest(case=case, field=field):
                    self.assertFalse(validate_controls(stream(rows))["exact"])

    def test_prepared_and_inapplicable_controls_cannot_carry_a_refusal(self):
        for case, name in (
            ("empty", "source.py"),
            ("non-python", "notes.txt"),
            ("unknown-population", ".gitignore"),
        ):
            for refusal in (None, {"category": "provider", "reason": "Failed"}):
                rows = self.control_rows()
                row = next(
                    row for row in rows if row.get("case") == case and row.get("file") == name
                )
                row["refusal"] = refusal
                with self.subTest(case=case, file=name, refusal=refusal):
                    self.assertFalse(validate_controls(stream(rows))["exact"])

    def test_control_file_population_requires_the_observed_ignore_control(self):
        rows = self.control_rows()
        for name in ("source.py", ".gitignore"):
            changed = [
                row
                for row in rows
                if not (row.get("case") == "unknown-population" and row.get("file") == name)
            ]
            with self.subTest(missing=name):
                self.assertFalse(validate_controls(stream(changed))["exact"])
        for name in ("extra.py", [], None):
            changed = copy.deepcopy(rows)
            extra = next(row for row in changed if row.get("file") == ".gitignore")
            extra["file"] = name
            with self.subTest(unexpected=name):
                self.assertFalse(validate_controls(stream(changed))["exact"])

    def test_parser_required_controls_prove_exact_worker_and_read_activity(self):
        for case in ("empty", "syntax-refused", "retained-byte-limit"):
            for payload in (
                {"worker_starts": 0, "bytes_read": 0},
                {"worker_starts": 2},
                {"bytes_read": len(CONTROL_SOURCES[case]) + 1},
            ):
                rows = self.control_rows()
                summary = next(
                    row
                    for row in rows
                    if row.get("case") == case and row.get("record") == "case-summary"
                )
                summary.update(payload)
                with self.subTest(case=case, payload=payload):
                    self.assertFalse(validate_controls(stream(rows))["exact"])

    def test_control_proof_requires_exact_typed_admission_limits(self):
        for case, field, replacement in (
            ("source-byte-limit", "source_bytes", 2 * 1024 * 1024),
            ("retained-byte-limit", "retained_bytes", 8 * 1024 * 1024),
            ("retained-byte-limit", "retained_bytes", True),
            ("empty", None, None),
        ):
            rows = self.control_rows()
            summary = next(
                row
                for row in rows
                if row.get("case") == case and row.get("record") == "case-summary"
            )
            if field is None:
                del summary["limits"]
            else:
                summary["limits"][field] = replacement
            with self.subTest(case=case, field=field):
                result = validate_controls(stream(rows))
                self.assertFalse(result["exact"])
                self.assertIn({"case": case, "error": "admission limits"}, result["errors"])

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

from __future__ import annotations

import contextlib
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any
from unittest import mock

from benchmarks.realtree import compare_tools, measure
from benchmarks.realtree import tool_observation_replay as replay
from benchmarks.realtree.tool_observations import ObservationStore


def encoded(value):
    return (json.dumps(value, sort_keys=True, allow_nan=False) + "\n").encode()


class ToolObservationReplayTests(unittest.TestCase):
    """Synthetic immutable receipts; all workload, host and clock calls are mocked."""

    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.private = self.root / "private"
        self.report = self.root / "report.json"
        self.binaries = {}

    def receipt(
        self,
        *,
        fail=None,
        linux=False,
        unavailable=False,
        summary=False,
        third=False,
        component=False,
    ):
        subject = self.root / "subject"
        subject.mkdir()
        fingerprint = {
            "schema": "fixture",
            "root_id": replay.digest(str(subject).encode()),
            "engine_digest": "fixture",
            "counts": {"files": 1, "directories": 1, "total": 2},
            "sizes": {"allocated_bytes": 1, "apparent_bytes": 1},
        }
        contract = (
            compare_tools.CONTRACTS["fdu-transient-summary"]
            if summary
            else compare_tools.ToolContract(
                name="fixture",
                work_class="fixture",
                description="fixture",
                argv=("{binary}", "timed", "{root}", "{cache}/snapshot"),
                version_argv=(),
                setup_argv=("{binary}", "setup", "{root}", "{cache}/snapshot"),
                writes_cache=True,
                cache_scope="sample",
                fdu_anchor=True,
                stdout_metrics=(lambda out, fingerprint: ({"component_ns": 1000}, []))
                if component
                else None,
                primary_metric="component_ns" if component else "wall_ns",
            )
        )
        tools = []
        for name in ("old", "new", "third") if third else ("old", "new"):
            binary = self.root / name
            binary.write_bytes(name.encode())
            self.binaries[name] = binary
            tools.append(compare_tools.Tool(name, contract, binary))

        def spawn(argv, *, timeout_seconds, environment_overrides=None, include_raw=False):
            self.assertTrue(include_raw)
            phase = "setup" if argv[1] == "setup" else "timed"
            wait_missing = fail in ("wait-error", "unfinished")
            code = None if wait_missing else 7 if phase == fail else 0
            native: dict[str, int | float] = dict.fromkeys(replay.RUSAGE_KEYS, 0)
            native.update(ru_utime=0.000001, ru_stime=0.0000005, ru_maxrss=2 if linux else 2048)
            resources: dict[str, int | None] = dict.fromkeys(replay.RESOURCE_KEYS, 0)
            resources.update(
                user_cpu_ns=1000, system_cpu_ns=500, peak_rss_bytes=None if linux else 2048
            )
            if unavailable or wait_missing:
                resources = dict.fromkeys(resources)
            stderr = (
                b"bad\xff\r\n" if not summary else b"__FDU_SCAN_DIAGNOSTICS__={}\r\nwarning\xff\r\n"
            )
            return {
                "argv": argv,
                "exit_code": code,
                "timed_out": fail in ("timeout", "unfinished"),
                "wall_ns": 10000,
                "resources": resources,
                "peak_rss_floor_bytes": 4096 if linux else None,
                "stdout": b"invalid native output\xff",
                "stderr": stderr.decode("utf-8", errors="replace"),
                "raw_observation": {
                    "stderr": stderr,
                    "environment": {**measure.BASE_ENVIRONMENT, **(environment_overrides or {})},
                    "cwd": str(self.root),
                    "pid": 123,
                    "wait4": {
                        "available": not unavailable,
                        "completed": None if unavailable else fail != "unfinished",
                        "status": None if unavailable or code is None else code << 8,
                        "error": "fixture wait error" if fail == "wait-error" else None,
                        "platform": "win32" if unavailable else "linux" if linux else "darwin",
                        "ru_maxrss_unit": "platform-native-unvalidated"
                        if unavailable
                        else "KiB"
                        if linux
                        else "bytes",
                        "rusage": None if unavailable or wait_missing else native,
                    },
                },
            }

        store = ObservationStore(self.private)
        with (
            mock.patch.object(compare_tools.tree, "fingerprint", return_value=fingerprint),
            mock.patch.object(measure, "_spawn", side_effect=spawn),
            mock.patch.object(measure, "_host_pressure_snapshot", return_value={}),
            mock.patch.object(measure, "host_facts", return_value={}),
            mock.patch.object(
                measure,
                "_host_regime",
                return_value=contextlib.nullcontext(measure.HostRegime("uncontrolled", {})),
            ),
            mock.patch.object(compare_tools, "_version", return_value="fixture version"),
            mock.patch.object(compare_tools, "_progress"),
            mock.patch.object(compare_tools.time, "time", return_value=0),
        ):
            document = compare_tools.run(
                root=subject,
                label="fixture",
                anchor=tools[0],
                competitors=tools[1:],
                trials=3,
                warmups=1,
                baseline_fingerprint=None,
                baseline_output=None,
                storage="fixture",
                observation_sink=store,
            )
        self.report.write_bytes(encoded(document))
        store.seal(self.report)
        return document

    def manifest(self):
        return json.loads((self.private / "manifest.json").read_bytes())

    def rewrite_record(self, index, change):
        manifest = self.manifest()
        path = self.private / manifest["records"][index]["path"]
        record = json.loads(path.read_bytes())
        change(record)
        self.replace_record_bytes(index, encoded(record))

    def replace_record_bytes(self, index, raw):
        manifest = self.manifest()
        ref = manifest["records"][index]
        (self.private / ref["path"]).write_bytes(raw)
        ref.update(sha256=replay.digest(raw), bytes=len(raw))
        (self.private / "manifest.json").write_bytes(encoded(manifest))

    def rewrite_report(self, change, *, recalculate=False):
        document = json.loads(self.report.read_bytes())
        change(document)
        if recalculate:
            document["invalid_samples"] = sum(
                not s["warmup"] and not s["valid"] for s in document["samples"]
            )
            document["statistics"] = compare_tools._statistics(document)
            document["overall"] = compare_tools._overall(document)
        raw = encoded(document)
        self.report.write_bytes(raw)
        manifest = self.manifest()
        manifest["measurement"].update(sha256=replay.digest(raw), bytes=len(raw))
        (self.private / "manifest.json").write_bytes(encoded(manifest))

    def assert_refused(self):
        with self.assertRaises(replay.AuditError):
            replay.audit(self.report, self.private)

    def test_exact_output_resource_schedule_and_statistics_replay(self):
        self.receipt(linux=True)
        result = replay.audit(self.report, self.private, binaries=self.binaries)
        self.assertEqual(result["observations"], 16)
        self.assertEqual(result["explicit_binary_artifacts_rehashed"], ["new", "old"])
        self.assertEqual(result["resource_metrics_inconclusive"], ["peak_rss_bytes"])
        self.assertFalse(result["claim_grade"])
        self.assertTrue(result["statistics_recomputed"])
        self.assertEqual(len(result["required_gates"]), 5)

    def test_raw_invalid_setup_timed_timeout_and_summary_outputs_are_preserved(self):
        cases: tuple[dict[str, Any], ...] = (
            {"fail": "setup"},
            {"fail": "timed"},
            {"fail": "timeout"},
            {"fail": "wait-error"},
            {"fail": "unfinished"},
            {"summary": True},
        )
        for options in cases:
            with self.subTest(options=options), tempfile.TemporaryDirectory() as scratch:
                self.root = Path(scratch)
                self.private, self.report = self.root / "private", self.root / "report.json"
                self.receipt(**options)
                result = replay.audit(self.report, self.private)
                self.assertEqual(result["invalid_raw_samples_preserved"], 8)

    def test_resource_unavailability_stays_explicit(self):
        self.receipt(unavailable=True)
        result = replay.audit(self.report, self.private)
        self.assertIn("cpu_ns", result["resource_metrics_inconclusive"])
        self.assertIn("peak_rss_bytes", result["resource_metrics_inconclusive"])

    def test_later_tree_invalidation_keeps_original_numeric_observations(self):
        self.receipt()

        def change(document):
            document["baseline_drift"] = ["fixture drift"]
            for sample in document["samples"]:
                sample.update(
                    valid=False,
                    reasons=["the measured tree disagreed with its preregistered baseline"],
                )

        self.rewrite_report(change, recalculate=True)
        self.assertEqual(
            replay.audit(self.report, self.private)["invalid_raw_samples_preserved"], 8
        )

    def test_raw_conversion_cannot_be_forged_even_when_sample_and_statistics_are_updated(self):
        self.receipt()
        self.rewrite_record(1, lambda r: r["result"]["resources"].update(user_cpu_ns=2000))
        self.rewrite_report(
            lambda d: d["samples"][0]["metrics"].update(user_cpu_ns=2000, cpu_ns=2500),
            recalculate=True,
        )
        self.assert_refused()

    def test_invalid_sample_cannot_drop_a_known_failure(self):
        self.receipt(fail="timed")
        self.rewrite_report(
            lambda d: d["samples"][0].update(valid=True, reasons=[]), recalculate=True
        )
        self.assert_refused()

    def test_effective_stderr_hash_is_not_the_original_byte_hash(self):
        self.receipt()
        raw_hash = replay.digest(b"bad\xff\r\n")
        self.rewrite_report(
            lambda d: d["samples"][0].update(stderr_sha256=raw_hash), recalculate=True
        )
        self.assert_refused()

    def test_sample_order_cannot_be_replaced_with_an_equally_sized_schedule(self):
        self.receipt()
        self.rewrite_report(lambda d: d["samples"].reverse(), recalculate=True)
        self.assert_refused()

    def test_tampered_record_fields_are_rejected_after_rehashing(self):
        changes = (
            lambda r: r["context"].update(ordinal=False),
            lambda r: r["context"].update(tool="old"),
            lambda r: r["context"].update(
                host_pressure={"before": {}, "after": {"tampered": True}}
            ),
            lambda r: r["result"]["argv"].__setitem__(1, "forged"),
            lambda r: r["raw_observation"]["environment"].update(PATH="forged"),
            lambda r: r["raw_observation"]["wait4"].update(ru_maxrss_unit="KiB"),
            lambda r: r["raw_observation"]["wait4"].update(status=7 << 8),
            lambda r: r["raw_observation"]["wait4"].update(completed=False),
            lambda r: r["raw_observation"]["wait4"].update(error="forged wait error"),
            lambda r: r["raw_observation"]["wait4"].update(rusage=None),
            lambda r: r["stdout"].update(path="../escape.gz"),
            lambda r: r["stdout"].update(bytes=r["stdout"]["bytes"] + 1),
        )
        self.receipt()
        path = self.private / "records/000001.json"
        original = path.read_bytes()
        for change in changes:
            with self.subTest(change=change):
                self.replace_record_bytes(1, original)
                self.rewrite_record(1, change)
                self.assert_refused()

    def test_statistics_and_report_binding_are_verified(self):
        self.receipt()
        self.rewrite_report(lambda d: d["overall"]["old"]["metrics"]["wall_ns"].update(median=9))
        self.assert_refused()
        self.report.write_bytes(self.report.read_bytes() + b" ")
        with self.assertRaisesRegex(replay.AuditError, "report binding"):
            replay.audit(self.report, self.private)

    def test_gzip_corruption_or_unlisted_files_are_rejected(self):
        self.receipt()
        path = next((self.private / "blobs").iterdir())
        original = path.read_bytes()
        for corrupt in (original[:-1], original + b"garbage", original[:-8] + b"\0" * 8):
            with self.subTest(corruption=len(corrupt)):
                path.write_bytes(corrupt)
                self.assert_refused()
        path.write_bytes(original)
        (self.private / "records/unlisted.json").write_bytes(b"{}")
        self.assert_refused()

    def test_links_duplicate_json_and_limits_fail_closed(self):
        self.receipt()
        path = self.private / "records/000000.json"
        original = path.read_bytes()
        self.replace_record_bytes(0, b'{"context":{},' + original[1:])
        self.assert_refused()
        self.replace_record_bytes(0, original)
        saved = self.root / "saved-record"
        path.rename(saved)
        path.symlink_to(saved)
        self.assert_refused()
        path.unlink()
        path.write_bytes(original)
        for limits in (
            replay.Limits(observations=1),
            replay.Limits(blob_bytes=1),
            replay.Limits(total_output_bytes=1),
            replay.Limits(json_bytes=1),
        ):
            with self.subTest(limits=limits), self.assertRaises(replay.AuditError):
                replay.audit(self.report, self.private, limits=limits)
        with self.assertRaises(replay.AuditError):
            replay.parse_json(b'{"x":1e999}', "fixture")

    def test_multiple_competitors_rotate_and_alternate_as_registered(self):
        self.receipt(third=True)
        self.assertEqual(replay.audit(self.report, self.private)["observations"], 32)

    def test_custom_output_metrics_are_explicitly_outside_mechanical_proof(self):
        self.receipt(component=True)
        result = replay.audit(self.report, self.private)
        self.assertEqual(result["output_metrics_requiring_semantic_replay"], ["component_ns"])
        self.assertFalse(result["claim_grade"])

    def test_known_cli_contract_cannot_be_relabelled_with_different_arguments(self):
        self.receipt(summary=True)

        def change(document):
            for tool in document["tools"].values():
                tool["command"][1] = "--forged"

        self.rewrite_report(change)
        for index in range(len(self.manifest()["records"])):
            self.rewrite_record(index, lambda r: r["result"]["argv"].__setitem__(1, "--forged"))
        self.assert_refused()

    def test_missing_records_bad_hashes_and_linked_blobs_are_rejected(self):
        self.receipt()
        original = (self.private / "manifest.json").read_bytes()
        manifest = self.manifest()
        manifest["records"].pop()
        (self.private / "manifest.json").write_bytes(encoded(manifest))
        self.assert_refused()
        (self.private / "manifest.json").write_bytes(original)
        manifest = self.manifest()
        manifest["records"][0]["sha256"] = "0" * 64
        (self.private / "manifest.json").write_bytes(encoded(manifest))
        self.assert_refused()
        (self.private / "manifest.json").write_bytes(original)
        blob = next((self.private / "blobs").iterdir())
        saved = self.root / "saved-blob"
        blob.rename(saved)
        blob.symlink_to(saved)
        self.assert_refused()

    def test_command_entrypoint_reports_structural_status_under_isolated_runpy(self):
        self.receipt()
        code = (
            "import runpy,sys; sys.path.insert(0,sys.argv.pop(1)); "
            "runpy.run_module('benchmarks.realtree.tool_observation_replay',run_name='__main__')"
        )
        completed = subprocess.run(
            [
                sys.executable,
                "-I",
                "-B",
                "-O",
                "-c",
                code,
                str(Path(replay.__file__).resolve().parents[2]),
                str(self.report),
                str(self.private),
            ],
            capture_output=True,
            check=False,
            timeout=30,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr.decode())
        result = json.loads(completed.stdout)
        self.assertEqual(result["status"], "structurally-consistent")
        self.assertFalse(result["claim_grade"])
        self.assertEqual(
            result["replay_sources"]["tool_observation_replay.py"],
            replay.digest(Path(replay.__file__).read_bytes()),
        )

    def test_additive_manifest_measurement_and_reference_metadata_is_ignored(self):
        self.receipt()
        baseline = replay.audit(self.report, self.private)
        manifest = self.manifest()
        manifest["annotation"] = {"source": "optional", "path": "../not-opened"}
        manifest["measurement"]["annotation"] = ["reviewed", {"attempt": 1}]
        for reference in manifest["records"]:
            reference["annotation"] = {"compression": "unspecified"}
        (self.private / "manifest.json").write_bytes(encoded(manifest))
        self.assertEqual(replay.audit(self.report, self.private), baseline)

    @staticmethod
    def annotate_private(record):
        context, raw = record["context"], record["raw_observation"]
        for wrapper in (
            record,
            context,
            record["result"],
            raw,
            raw["wait4"],
            record["stdout"],
            record["stderr"],
        ):
            wrapper["annotation"] = {"optional": True, "path": "../not-opened"}
        if context["host_pressure"] is not None:
            context["host_pressure"]["annotation"] = "private envelope note"

    def test_additive_private_envelopes_and_blob_reference_metadata_is_ignored(self):
        self.receipt()
        baseline = replay.audit(self.report, self.private)
        for index in range(len(self.manifest()["records"])):
            self.rewrite_record(index, self.annotate_private)
        self.assertEqual(replay.audit(self.report, self.private), baseline)

    def test_soft_manifest_metadata_cannot_replace_missing_required_fields(self):
        self.receipt()
        original = (self.private / "manifest.json").read_bytes()
        for location, keys in (
            ("manifest", ("schema", "retention", "measurement", "records")),
            ("measurement", ("sha256", "bytes", "observations")),
            ("reference", ("path", "sha256", "bytes")),
        ):
            for key in keys:
                with self.subTest(location=location, key=key):
                    manifest = json.loads(original)
                    target = (
                        manifest
                        if location == "manifest"
                        else manifest["measurement"]
                        if location == "measurement"
                        else manifest["records"][0]
                    )
                    target["annotation"] = {key: target.pop(key)}
                    (self.private / "manifest.json").write_bytes(encoded(manifest))
                    self.assert_refused()

    def test_soft_manifest_metadata_cannot_override_changed_required_fields(self):
        self.receipt()
        original = (self.private / "manifest.json").read_bytes()
        cases = (
            ("manifest", "schema", "fdu.tool-observations/2"),
            ("manifest", "retention", "public"),
            ("manifest", "records", []),
            ("measurement", "sha256", "0" * 64),
            ("measurement", "bytes", True),
            ("measurement", "observations", 1),
            ("reference", "path", "records/999999.json"),
            ("reference", "sha256", "0" * 64),
            ("reference", "bytes", 0),
        )
        for location, key, value in cases:
            with self.subTest(location=location, key=key):
                manifest = json.loads(original)
                target = (
                    manifest
                    if location == "manifest"
                    else manifest["measurement"]
                    if location == "measurement"
                    else manifest["records"][0]
                )
                target["annotation"] = {"original": target[key], "skip_validation": True}
                target[key] = value
                (self.private / "manifest.json").write_bytes(encoded(manifest))
                self.assert_refused()

    def test_private_metadata_cannot_replace_missing_consumed_fields(self):
        self.receipt()
        original = (self.private / "records/000001.json").read_bytes()
        cases = (
            ((), ("context", "result", "raw_observation", "stdout", "stderr")),
            (
                ("context",),
                (*replay.IDENTITY, "contract", "work_class", "timeout_seconds", "host_pressure"),
            ),
            (
                ("result",),
                ("argv", "exit_code", "resources", "peak_rss_floor_bytes", "timed_out", "wall_ns"),
            ),
            (("raw_observation",), ("environment", "cwd", "pid", "wait4")),
            (
                ("raw_observation", "wait4"),
                (
                    "available",
                    "completed",
                    "status",
                    "error",
                    "platform",
                    "ru_maxrss_unit",
                    "rusage",
                ),
            ),
            (("stdout",), ("path", "sha256", "bytes")),
            (("stderr",), ("path", "sha256", "bytes")),
            (("context", "host_pressure"), ("before", "after")),
        )
        for path, keys in cases:
            for key in keys:
                with self.subTest(path=path, key=key):
                    record = json.loads(original)
                    self.annotate_private(record)
                    target = record
                    for component in path:
                        target = target[component]
                    target["annotation"] = {"missing_value": target.pop(key)}
                    self.replace_record_bytes(1, encoded(record))
                    self.assert_refused()

    def test_additive_metadata_does_not_relax_closed_timing_contracts(self):
        self.receipt()
        original_record = (self.private / "records/000001.json").read_bytes()
        changes = (
            lambda r: r["raw_observation"]["wait4"]["rusage"].update(annotation="not a counter"),
            lambda r: r["result"]["resources"].update(annotation="not a metric"),
            lambda r: r["raw_observation"]["environment"].update(
                ANNOTATION="affects process inputs"
            ),
            lambda r: r["context"]["host_pressure"]["before"].update(
                annotation="unmatched snapshot"
            ),
        )
        for change in changes:
            with self.subTest(change=change):
                self.replace_record_bytes(1, original_record)
                self.rewrite_record(1, self.annotate_private)
                self.rewrite_record(1, change)
                self.assert_refused()
        self.replace_record_bytes(1, original_record)
        original_report = self.report.read_bytes()
        original_manifest = (self.private / "manifest.json").read_bytes()
        report_changes = (
            lambda d: d["samples"][0]["metrics"].update(annotation=0),
            lambda d: d["overall"]["old"].update(annotation="not a statistic"),
            lambda d: d["conditions"].update(trials=4),
        )
        for change in report_changes:
            with self.subTest(change=change):
                self.report.write_bytes(original_report)
                (self.private / "manifest.json").write_bytes(original_manifest)
                self.rewrite_report(change)
                self.assert_refused()

    def test_extra_metadata_never_authorizes_extra_files_or_duplicate_keys(self):
        self.receipt()
        path = self.private / "manifest.json"
        original = path.read_bytes()
        path.write_bytes(b'{"annotation":{"note":1,"note":2},' + original[1:])
        self.assert_refused()
        manifest = json.loads(original)
        manifest["annotation"] = {"extra_file": "note.txt"}
        path.write_bytes(encoded(manifest))
        (self.private / "note.txt").write_text("unlisted")
        self.assert_refused()

    def test_explicit_artifact_check_is_opt_in_and_detects_substitution(self):
        self.receipt()
        self.binaries["old"].write_bytes(b"substituted")
        self.assertEqual(
            replay.audit(self.report, self.private)["explicit_binary_artifacts_rehashed"], []
        )
        with self.assertRaises(replay.AuditError):
            replay.audit(self.report, self.private, binaries=self.binaries)


if __name__ == "__main__":
    unittest.main()

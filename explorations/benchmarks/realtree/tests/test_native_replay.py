"""Replay actual collector-shaped in-memory observations and reject altered evidence."""

from __future__ import annotations

import copy
import json
import sys
import unittest
from pathlib import Path
from unittest import mock

if __package__ in {None, ""}:
    sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from benchmarks.realtree import native_replay as replay  # noqa: E402
from benchmarks.realtree import native_frontends as collector  # noqa: E402
from test_native_frontends import Fixtures, SOURCES, build_receipt, provenance, receipts  # noqa: E402


def run(*, change=None, **settings):
    fixture = Fixtures()

    def spawn(argv, **kwargs):
        observed = fixture.spawn(argv, **kwargs)
        observed["resources"].update(input_blocks=0, output_blocks=0)
        if change is not None:
            change(fixture, observed)
        return observed

    return fixture.run(spawn=spawn, **settings)


def check(document, *, build_raw=None, hook=None):
    original, entities = receipts()
    return replay.replay(document, original_qualification_raw=original,
        entity_qualification_raw=entities, build_receipt_raw=build_raw, collector_replay_hook=hook)


class NativeReplayTests(unittest.TestCase):
    def test_complete_bound_and_unbound_runs_recompute_the_same_statistics(self):
        unbound = run()
        result = check(unbound)
        self.assertEqual(result.statistics, unbound["statistics"])
        self.assertEqual((result.files, result.entities), (2, 1))
        self.assertEqual(result.cell_status, "complete")
        self.assertEqual(result.build_binding, "absent")
        self.assertTrue(result.has_paired_wall_interval)
        self.assertFalse(result.claim_grade)
        self.assertEqual(result.evidence_class, "controlled-exploratory")
        raw = build_receipt()
        bound = run(build_receipt_raw=raw, build_receipt_sha256=collector._sha256(raw),
            executable_size_bytes=len(b"pinned executable identity"))
        self.assertEqual(check(bound, build_raw=raw).build_binding, "externally-pinned-at-start")
        with self.assertRaisesRegex(replay.ReplayError, "original build receipt bytes"):
            check(bound)
        with self.assertRaises(replay.ReplayError):
            check(bound, build_raw=raw + b" ")
        with self.assertRaisesRegex(replay.ReplayError, "retroactively"):
            check(unbound, build_raw=raw)

    def test_insufficient_pairs_never_acquire_an_interval_or_zero_change(self):
        for trials in (1, 2):
            document = run(trials=trials)
            result = check(document)
            self.assertEqual(result.cell_status, "complete")
            self.assertFalse(result.has_paired_wall_interval)
            metrics = result.statistics[collector.JOB]["comparisons"]["swcNext_vs_oxc"]["metrics"]
            self.assertIsNone(metrics["wall_ns"])
            damaged = copy.deepcopy(document)
            damaged["statistics"][collector.JOB]["comparisons"]["swcNext_vs_oxc"]["metrics"]["wall_ns"] = {
                "median_change_pct": 0.0, "ci95_change_pct": [0.0, 0.0],
            }
            with self.assertRaisesRegex(replay.ReplayError, "statistics"):
                check(damaged)

    def test_inconclusive_samples_preserve_raw_observations_and_pair_quarantine(self):
        for failure in ("rows", "rss", "exit", "timeout", "stderr", "launch"):
            def change(fixture, observed, failure=failure):
                if len(fixture.calls) != 3:
                    return
                if failure == "rows":
                    report = json.loads(observed["stdout"])
                    report["files"][1]["entityChecksum"] = "wrong"
                    observed["stdout"] = json.dumps(report).encode()
                elif failure == "rss":
                    observed["resources"]["peak_rss_bytes"] = None
                elif failure == "exit":
                    observed["exit_code"] = 1
                elif failure == "timeout":
                    observed["timed_out"] = True
                elif failure == "stderr":
                    observed["stderr"] = "injected refusal"
                elif failure == "launch":
                    raise OSError("injected launch failure")
            with self.subTest(failure=failure):
                document = run(change=change)
                self.assertEqual(check(document).cell_status, "inconclusive")
                self.assertEqual(document["invalid_samples"], 2)
                for mutate in (
                    lambda value: value.update(cell_status="complete"),
                    lambda value: value.update(invalid_samples=0),
                    lambda value: value["samples"][2].update(valid=True),
                    lambda value: value["samples"][3].update(valid=True,
                        metrics=value["observations"][3]["raw_metrics"]),
                ):
                    damaged = copy.deepcopy(document)
                    mutate(damaged)
                    with self.assertRaises(replay.ReplayError):
                        check(damaged)

    def test_identity_interruption_allows_only_an_explicit_schedule_prefix(self):
        for stop in (2, 5):
            checks = 0
            def verify(stop=stop):
                nonlocal checks
                checks += 1
                if checks == stop:
                    raise collector.CollectionError("injected identity change")
            document = run(verify=verify)
            self.assertEqual(check(document).cell_status, "inconclusive")
            damaged = copy.deepcopy(document)
            damaged["invalidation_reasons"] = []
            with self.assertRaisesRegex(replay.ReplayError, "partial schedules"):
                check(damaged)
        captures = 0
        def host(root):
            nonlocal captures
            captures += 1
            value = provenance()
            if captures == 2:
                value["host"]["class_id"] = "changed"
            return value
        document = run(host=host)
        self.assertEqual(check(document).cell_status, "inconclusive")
        document["invalidation_reasons"] = []
        with self.assertRaisesRegex(replay.ReplayError, "provenance change"):
            check(document)

    def test_order_scope_counts_metrics_and_statistics_cannot_be_retyped(self):
        original = run()
        for mutate in (
            lambda value: value.update(schema="another-schema"),
            lambda value: value.update(claim_grade=True),
            lambda value: value.update(debugPath="/private/path"),
            lambda value: value.update(samples=None),
            lambda value: value["conditions"].update(campaign_stage="held-out"),
            lambda value: value["conditions"].update(native_passes_per_child=99),
            lambda value: value["conditions"].update(observed_samples=7),
            lambda value: value["conditions"]["host_acceptance"]["initial"].update(cpu_busy_pct=90),
            lambda value: value["samples"].reverse(),
            lambda value: value["samples"][0].update(job="default-tree"),
            lambda value: value["observations"][0].update(variant="other"),
            lambda value: value["observations"][0].update(launch_error="OSError"),
            lambda value: value["observations"][0]["raw_metrics"].update(cpu_ns=999),
            lambda value: value["observations"][0]["raw_metrics"].update(blocked_ns=0),
            lambda value: value["samples"][0]["metrics"].update(user_cpu_ns=101),
            lambda value: value["samples"][0]["reasons"].append("unobserved reason"),
            lambda value: value["samples"][0]["probe"]["files"][1].update(entityChecksum="f"*16),
            lambda value: value["workload"]["files"][1].update(source_checksum="f"*16),
            lambda value: value["workload"]["files"][0].update(source_checksum="f"*16),
            lambda value: value["workload"].update(original_qualification_sha256="f"*64),
            lambda value: value["statistics"][collector.JOB]["variants"]["oxc"]["metrics"]["wall_ns"].update(median=999),
            lambda value: value["statistics"][collector.JOB]["comparisons"]["swcNext_vs_oxc"]["metrics"]["wall_ns"].update(ci95_change_pct=[-50, -40]),
        ):
            damaged = copy.deepcopy(original)
            mutate(damaged)
            with self.assertRaises(replay.ReplayError):
                check(damaged)

    def test_qualification_bytes_and_full_ordered_rows_are_required(self):
        document = run()
        original, entity_raw = receipts()
        with self.assertRaisesRegex(replay.ReplayError, "byte binding"):
            replay.replay(document, original_qualification_raw=original + b" ",
                entity_qualification_raw=entity_raw)
        for mutate in (
            lambda value: value.update(files=None),
            lambda value: value["files"].pop(0),
            lambda value: value["files"][1]["entities"][0].update(owner=999),
            lambda value: value["files"][1]["entities"][0].update(name="other"),
        ):
            damaged = copy.deepcopy(document)
            entities = json.loads(entity_raw)
            mutate(entities)
            altered_raw = json.dumps(entities).encode()
            damaged["workload"]["entity_qualification_sha256"] = collector._sha256(altered_raw)
            with self.assertRaises(replay.ReplayError):
                replay.replay(damaged, original_qualification_raw=original,
                    entity_qualification_raw=altered_raw)

    def test_file_payload_and_issuer_checks_are_explicitly_delegated(self):
        document = run()
        document["workload"]["files"][1]["source_checksum"] = "f" * 16
        for sample in document["samples"]:
            sample["probe"]["files"][1]["sourceChecksum"] = "f" * 16
        # SHA-256 does not reveal the original nonempty payload or its FNV digest.
        result = check(document)
        self.assertFalse(result.collector_hook_checked)
        self.assertTrue(any("not rederived" in text for text in result.limitations))
        def verify_sources(run):
            for file in run["workload"]["files"]:
                expected = collector._receipt_contract().fnv1a64(SOURCES[file["path"]])
                if file["source_checksum"] != expected:
                    raise replay.ReplayError("collector hook source digest differs")
        with self.assertRaisesRegex(replay.ReplayError, "hook source digest"):
            check(document, hook=verify_sources)
        result = check(run(), hook=verify_sources)
        self.assertTrue(result.collector_hook_checked)
        self.assertFalse(result.claim_grade)

    def test_serial_native_wall_endpoints_cannot_exceed_the_child(self):
        def change(fixture, observed):
            if len(fixture.calls) == 3:
                probe = json.loads(observed["stdout"])
                for sample in probe["samples"]:
                    sample["parseAndEntitiesAndAstDropNs"] = 101
                observed["stdout"] = json.dumps(probe).encode()

        document = run(change=change, trials=4)
        self.assertEqual(check(document).cell_status, "inconclusive")
        sample = document["samples"][2]
        self.assertEqual(sample["reasons"], [collector.NATIVE_WALL_BOUND_REASON])
        self.assertEqual(sample["probe"]["samples"][0]["parseAndEntitiesAndAstDropNs"], 101)
        self.assertEqual(document["invalid_samples"], 2)

        fabricated = run()
        for sample in fabricated["samples"][2]["probe"]["samples"]:
            sample["parseAndEntitiesAndAstDropNs"] = 101
        with self.assertRaises(replay.ReplayError):
            check(fabricated)

    def test_impossible_sample_pressure_quarantines_the_whole_ordinal(self):
        calls = 0

        def snapshot(regime):
            nonlocal calls
            calls += 1
            return {**regime.initial, "cpu_busy_pct": -1 if calls == 5 else 1}

        document = run(snapshot=snapshot, trials=4)
        self.assertEqual(check(document).cell_status, "inconclusive")
        self.assertEqual(document["invalid_samples"], 2)
        self.assertIn("quiet-host cpu_busy_pct was out of range before the sample",
            document["samples"][2]["reasons"])

        fabricated = run()
        fabricated["samples"][2]["host_pressure"]["before"]["cpu_busy_pct"] = -1
        with self.assertRaises(replay.ReplayError):
            check(fabricated)

    def test_cpu_above_wall_preserves_unknown_blocked_time(self):
        def parallel(fixture, observed):
            observed["resources"]["user_cpu_ns"] = 300
        document = run(change=parallel)
        result = check(document)
        self.assertEqual(result.cell_status, "complete")
        self.assertIsNone(document["samples"][0]["metrics"]["blocked_ns"])

    def test_replay_observes_no_files_or_host_and_does_not_mutate_inputs(self):
        document = run()
        snapshot = copy.deepcopy(document)
        with (
            mock.patch.object(Path, "read_bytes", side_effect=AssertionError("file read")),
            mock.patch.object(collector.measure, "_spawn", side_effect=AssertionError("process")),
            mock.patch.object(collector.measure, "_host_pressure_snapshot",
                side_effect=AssertionError("host observed")),
        ):
            self.assertEqual(check(document).statistics, snapshot["statistics"])
        self.assertEqual(document, snapshot)


if __name__ == "__main__":
    unittest.main()

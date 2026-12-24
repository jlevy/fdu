"""Tests for the real-tree performance harness.

The harness makes claims about a codebase's speed, so the harness itself has to be
worth believing. These tests cover the three things that would make a result a lie:
leaking a path from a private tree, failing to notice that the tree changed, and
calling a difference significant when it is noise.
"""

from __future__ import annotations

import contextlib
import io
import json
import os
import shutil
import statistics
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from benchmarks import corpus as corpus_tools
from benchmarks.realtree import __main__ as realtree_cli
from benchmarks.realtree import ledger, measure, profile, tree


def _write(path: Path, contents: bytes = b"x") -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(contents)


class ReferenceTreeTests(unittest.TestCase):
    def setUp(self) -> None:
        self.scratch = Path(tempfile.mkdtemp(prefix="fdu-realtree-test-"))
        self.addCleanup(shutil.rmtree, self.scratch, ignore_errors=True)
        self.root = self.scratch / "tree"
        _write(self.root / "alpha.txt", b"hello")
        _write(self.root / "nested" / "beta.rs", b"fn main() {}")
        _write(self.root / "nested" / "deeper" / "gamma.json", b"{}")

    def test_fingerprint_counts_every_entry_once(self) -> None:
        document = tree.fingerprint(self.root, label="fixture")
        # 3 files + 2 directories + the root itself.
        self.assertEqual(document["counts"]["total"], 6)
        self.assertEqual(document["counts"]["files"], 3)
        self.assertEqual(document["counts"]["directories"], 3)
        self.assertEqual(document["sizes"]["apparent_bytes"], 5 + 12 + 2)
        self.assertEqual(
            document["newest_file_mtime_ns"],
            max(path.stat().st_mtime_ns for path in self.root.rglob("*") if path.is_file()),
        )
        self.assertEqual(document["max_depth"], 3)

    @unittest.skipUnless(os.name == "posix", "st_ctime_ns is a status change time on POSIX")
    def test_fingerprint_reads_the_newest_file_on_the_change_clock_too(self) -> None:
        # A backdated modification time is what a copy or an extracted archive leaves; the
        # change clock an fdu report reads by default still sees the file as new.
        files = [path for path in self.root.rglob("*") if path.is_file()]
        for path in files:
            os.utime(path, ns=(1_000_000_000, 1_000_000_000))
        newest_ctime = max(os.lstat(path).st_ctime_ns for path in files)

        document = tree.fingerprint(self.root, label="fixture")

        self.assertEqual(document["newest_file_mtime_ns"], 1_000_000_000)
        self.assertGreaterEqual(document["newest_file_changed_ns"], newest_ctime)
        self.assertGreater(document["newest_file_changed_ns"], document["newest_file_mtime_ns"])
        self.assertEqual(document["schema"], tree.FINGERPRINT_SCHEMA)

    def test_the_change_clock_is_the_newer_time_and_mtime_where_unobserved(self) -> None:
        def changed(mtime_ns: int, ctime_ns: int) -> int:
            metadata = SimpleNamespace(st_mtime_ns=mtime_ns, st_ctime_ns=ctime_ns)
            return tree._change_time_ns(metadata)

        self.assertEqual(changed(10, 30), 30)
        # A modification time set into the future is not hidden by an older status change.
        self.assertEqual(changed(50, 30), 50)
        # A zero status change time was not observed; it is never 1970.
        self.assertEqual(changed(-5, 0), -5)

    def test_fingerprint_keeps_directory_blocks_apart_from_file_blocks(self) -> None:
        document = tree.fingerprint(self.root, label="fixture")
        directories = [self.root, self.root / "nested", self.root / "nested" / "deeper"]
        files = [path for path in self.root.rglob("*") if path.is_file()]

        self.assertEqual(
            document["sizes"]["directory_allocated_bytes"],
            sum(tree._allocated_bytes(os.lstat(path)) for path in directories),
        )
        self.assertEqual(
            document["sizes"]["allocated_bytes"],
            sum(tree._allocated_bytes(os.lstat(path)) for path in files),
        )

    def test_allocated_bytes_use_apparent_size_when_blocks_are_unavailable(self) -> None:
        metadata = SimpleNamespace(st_size=7, st_blocks=2)
        with mock.patch("benchmarks.realtree.tree.os.name", "posix"):
            self.assertEqual(tree._allocated_bytes(metadata), 1024)
        with mock.patch("benchmarks.realtree.tree.os.name", "nt"):
            self.assertEqual(tree._allocated_bytes(metadata), 7)

    def test_fingerprint_discloses_no_path_or_name(self) -> None:
        document = tree.fingerprint(self.root, label="fixture")
        serialized = json.dumps(document)
        for secret in ("alpha", "beta", "gamma", "nested", "deeper", str(self.root)):
            self.assertNotIn(secret, serialized, f"fingerprint leaked {secret!r} from the tree")

    def test_fingerprint_quantifies_hardlinks_without_disclosing_names(self) -> None:
        linked = self.root / "nested" / "linked-copy.txt"
        os.link(self.root / "alpha.txt", linked)
        linked_allocated = int(linked.stat().st_blocks) * 512

        document = tree.fingerprint(self.root, label="fixture")

        self.assertEqual(
            document["hardlinks"],
            {
                "groups": 1,
                "linked_file_entries": 2,
                "duplicate_file_entries": 1,
                "duplicate_apparent_bytes": 5,
                "duplicate_allocated_bytes": linked_allocated,
            },
        )
        serialized = json.dumps(document)
        self.assertNotIn("linked-copy", serialized)
        self.assertNotIn("alpha", serialized)

    def test_root_id_identifies_without_disclosing(self) -> None:
        document = tree.fingerprint(self.root, label="fixture")
        self.assertEqual(len(document["root_id"]), 64)
        self.assertEqual(document["root_id"], tree.root_id(self.root))
        self.assertNotEqual(document["root_id"], tree.root_id(self.scratch))

    def test_identical_observations_compare_equal(self) -> None:
        first = tree.fingerprint(self.root, label="fixture")
        second = tree.fingerprint(self.root, label="fixture")
        self.assertEqual(tree.compare(second, first), [])

    def test_fingerprint_schema_drift_is_not_comparable(self) -> None:
        current = tree.fingerprint(self.root, label="fixture")
        baseline = dict(current)
        baseline["schema"] = "fdu-reference-tree-v1"

        self.assertIn("schema differs", " ".join(tree.compare(current, baseline)))

    def test_content_change_is_detected(self) -> None:
        before = tree.fingerprint(self.root, label="fixture")
        _write(self.root / "alpha.txt", b"hello there")
        after = tree.fingerprint(self.root, label="fixture")
        reasons = tree.compare(after, before)
        self.assertTrue(reasons)
        self.assertIn("contents changed", reasons[0])

    def test_added_entry_is_detected(self) -> None:
        before = tree.fingerprint(self.root, label="fixture")
        _write(self.root / "nested" / "new.txt", b"new")
        after = tree.fingerprint(self.root, label="fixture")
        self.assertTrue(tree.compare(after, before))

    def test_metadata_only_change_is_detected(self) -> None:
        # Size and name are identical; only mtime moved. A fingerprint that missed
        # this would let a rewritten file pass as an unchanged tree.
        before = tree.fingerprint(self.root, label="fixture")
        target = self.root / "alpha.txt"
        os.utime(target, ns=(1_000_000_000, 1_000_000_000))
        after = tree.fingerprint(self.root, label="fixture")
        self.assertTrue(tree.compare(after, before))

    def test_a_different_root_is_never_comparable(self) -> None:
        other = self.scratch / "other"
        shutil.copytree(self.root, other)
        self.assertIn(
            "root differs from the baseline root",
            " ".join(
                tree.compare(
                    tree.fingerprint(other, label="x"), tree.fingerprint(self.root, label="x")
                )
            ),
        )

    def test_probe_summary_must_match_the_oracle(self) -> None:
        document = tree.fingerprint(self.root, label="fixture")
        agreeing = {
            "dirs": document["counts"]["directories"],
            "entries": document["counts"]["total"],
            "files": document["counts"]["files"],
            "other": document["counts"]["other"],
            "symlinks": document["counts"]["symlinks"],
            "apparent_bytes": document["sizes"]["apparent_bytes"],
            "allocated_bytes": document["sizes"]["allocated_bytes"],
            "newest_file_mtime_ns": document["newest_file_mtime_ns"],
            "engine_digest": document["engine_digest"],
        }
        self.assertIsNone(tree.probe_agrees(document, agreeing))

        for field in ("entries", "files", "apparent_bytes", "engine_digest"):
            wrong = dict(agreeing)
            wrong[field] = "wrong" if field == "engine_digest" else 0
            self.assertIsNotNone(
                tree.probe_agrees(document, wrong),
                f"a probe reporting the wrong {field} was accepted",
            )

    def test_missing_summary_is_a_disagreement(self) -> None:
        document = tree.fingerprint(self.root, label="fixture")
        self.assertIsNotNone(tree.probe_agrees(document, None))

    def test_harness_state_must_live_outside_the_measured_tree(self) -> None:
        with self.assertRaisesRegex(SystemExit, "outside the measured --root"):
            realtree_cli._require_external(
                self.root, self.root / "results", description="result directory"
            )

        realtree_cli._require_external(
            self.root, self.scratch / "results", description="result directory"
        )

    def test_generated_corpus_binding_is_verified_and_path_free(self) -> None:
        run_root = corpus_tools.reserve_run_directory(self.scratch / "generated")
        corpus_tools.create_corpus(run_root, "phased-fast-slow", target_entries=40)
        manifest_path = run_root / corpus_tools.MANIFEST_NAME

        bound = realtree_cli._verified_corpus_manifest(
            run_root / corpus_tools.CORPUS_NAME, manifest_path
        )

        self.assertEqual(bound["recipe_id"], "phased-fast-slow")
        serialized = json.dumps(bound)
        self.assertNotIn(str(run_root), serialized)
        self.assertNotIn("records", bound)
        with self.assertRaisesRegex(SystemExit, "does not describe"):
            realtree_cli._verified_corpus_manifest(self.root, manifest_path)


class StatisticsTests(unittest.TestCase):
    @staticmethod
    def _diagnostic_probe(outcome: str = "fixed") -> bytes:
        windows = []
        if outcome != "fixed":
            windows = [
                {
                    "active_workers": 6,
                    "decision": {
                        "held": "hold",
                        "scaled_up": "scale_up",
                        "undecided": "undecided",
                    }.get(outcome, "hold"),
                    "end_entry_ordinal": 16_384,
                    "handoff_backlog": 1,
                    "in_flight_directories": 4,
                    "observed_chunks": 1,
                    "observed_entries": 16_384,
                    "observed_work_ns": 16_384_000,
                    "ready_directories": 8,
                    "requested_workers": 16 if outcome == "scaled_up" else None,
                    "sequence": 0,
                    "start_entry_ordinal": 0,
                    "work_ns_per_entry": 1_000,
                    "work_ns_per_entry_unavailable_reason": None,
                }
            ]
        document = {
            "component_ns": 1,
            "schema": "fdu-perf-probe-v1",
            "summary": {"complete": True, "dirs_read": 4, "errors": 0},
            "scan_diagnostics": {
                "schema": "fdu-scan-diagnostics-v1",
                "backend": {
                    "macos_bulk_attempts": 4,
                    "macos_bulk_successes": 3,
                    "macos_bulk_fallbacks": 1,
                    "portable_attempts": 1,
                    "portable_directory_reads": 1,
                    "unavailable_reason": None,
                },
                "worker_policy": {
                    "available_parallelism": 16,
                    "calibration_chunks": 0 if outcome == "fixed" else 1,
                    "calibration_entries": 0 if outcome == "fixed" else 16_384,
                    "calibration_window_entries": None if outcome == "fixed" else 16_384,
                    "calibration_work_ns": 0 if outcome == "fixed" else 16_384_000,
                    "controller": "shipped_one_shot",
                    "events_truncated": False,
                    "handoff_backlog_at_finish": 0,
                    "handoff_backlog_high_water": 2,
                    "in_flight_directories_at_finish": 0,
                    "initial_workers": 6,
                    "maximum_workers": 16,
                    "outcome": outcome,
                    "peak_active_workers": 16 if outcome == "scaled_up" else 6,
                    "ready_directories_at_finish": 0,
                    "slow_threshold_ns_per_entry": None if outcome == "fixed" else 20_000,
                    "windows": windows,
                    "worker_expansions": 1 if outcome == "scaled_up" else 0,
                    "workers_spawned": 16 if outcome == "scaled_up" else 6,
                },
            },
        }
        return json.dumps(document).encode()

    def test_claim_grade_scan_diagnostics_are_retained_and_validated(self) -> None:
        document, reasons = measure._read_probe_output(
            self._diagnostic_probe(),
            require_scan_diagnostics=True,
            require_macos_backend=True,
        )

        self.assertEqual(reasons, [])
        self.assertEqual(document["scan_diagnostics"]["schema"], "fdu-scan-diagnostics-v1")

    def test_timing_rejects_explicitly_disabled_probe_oracle(self) -> None:
        document = json.loads(self._diagnostic_probe())
        document["oracle_enabled"] = False

        _, reasons = measure._read_probe_output(json.dumps(document).encode())

        self.assertIn("probe oracle was disabled in a timing run", reasons)

    def test_timing_accepts_legacy_probe_without_oracle_label(self) -> None:
        _, reasons = measure._read_probe_output(self._diagnostic_probe())

        self.assertEqual(reasons, [])

    def test_claim_grade_scan_rejects_truncated_or_unobservable_policy(self) -> None:
        encoded = self._diagnostic_probe("undecided")
        document = json.loads(encoded)
        document["scan_diagnostics"]["worker_policy"]["events_truncated"] = True

        _, reasons = measure._read_probe_output(
            json.dumps(document).encode(), require_scan_diagnostics=True
        )

        joined = "\n".join(reasons)
        self.assertIn("trace is truncated", joined)
        self.assertIn("policy was not observable", joined)

    def test_claim_grade_macos_scan_rejects_null_backend_counts(self) -> None:
        document = json.loads(self._diagnostic_probe())
        backend = document["scan_diagnostics"]["backend"]
        backend["macos_bulk_attempts"] = None
        backend["macos_bulk_successes"] = None
        backend["macos_bulk_fallbacks"] = None
        backend["unavailable_reason"] = "not macOS"

        _, reasons = measure._read_probe_output(
            json.dumps(document).encode(),
            require_scan_diagnostics=True,
            require_macos_backend=True,
        )

        self.assertIn("required macOS bulk/fallback counts are unavailable", reasons)

    def test_linux_scan_counts_native_listings_beside_portable_ones(self) -> None:
        document = json.loads(self._diagnostic_probe())
        document["scan_diagnostics"]["backend"] = {
            "linux_dents_attempts": 4,
            "linux_dents_fallbacks": 1,
            "linux_dents_successes": 3,
            "macos_bulk_attempts": None,
            "macos_bulk_fallbacks": None,
            "macos_bulk_successes": None,
            "portable_attempts": 1,
            "portable_directory_reads": 1,
            "unavailable_reason": "macOS bulk directory enumeration is unavailable on this platform",
        }

        _, reasons = measure._read_probe_output(
            json.dumps(document).encode(), require_scan_diagnostics=True
        )
        self.assertEqual(reasons, [])

        backend = document["scan_diagnostics"]["backend"]
        backend["linux_dents_attempts"] = 5
        document["summary"]["dirs_read"] += 1
        _, reasons = measure._read_probe_output(
            json.dumps(document).encode(), require_scan_diagnostics=True
        )
        self.assertIn("Linux native/fallback counts are inconsistent", reasons)
        self.assertIn("portable backend count disagrees with reported directories read", reasons)

    def test_claim_grade_scan_cross_checks_trace_and_backend_aggregates(self) -> None:
        document = json.loads(self._diagnostic_probe("held"))
        policy = document["scan_diagnostics"]["worker_policy"]
        policy["calibration_entries"] -= 1
        document["summary"]["dirs_read"] += 1

        _, reasons = measure._read_probe_output(
            json.dumps(document).encode(),
            require_scan_diagnostics=True,
            require_macos_backend=True,
        )

        self.assertIn("calibration entry aggregate disagrees with policy windows", reasons)
        self.assertIn("backend counts disagree with reported directories read", reasons)

    def test_generated_phase_claim_is_validated_from_the_trace(self) -> None:
        document = json.loads(self._diagnostic_probe("held"))
        policy = document["scan_diagnostics"]["worker_policy"]
        policy["windows"].append(
            {
                "active_workers": 6,
                "decision": "observe_slow",
                "end_entry_ordinal": 32_768,
                "handoff_backlog": 1,
                "in_flight_directories": 4,
                "observed_chunks": 1,
                "observed_entries": 16_384,
                "observed_work_ns": 655_360_000,
                "ready_directories": 8,
                "requested_workers": None,
                "sequence": 1,
                "start_entry_ordinal": 16_384,
                "work_ns_per_entry": 40_000,
                "work_ns_per_entry_unavailable_reason": None,
            }
        )

        _, reasons = measure._read_probe_output(
            json.dumps(document).encode(),
            require_scan_diagnostics=True,
            require_macos_backend=True,
            expected_phase_profile="fast-prefix-slow-suffix",
        )
        self.assertEqual(reasons, [])

        _, reversed_reasons = measure._read_probe_output(
            json.dumps(document).encode(),
            require_scan_diagnostics=True,
            require_macos_backend=True,
            expected_phase_profile="slow-prefix-fast-suffix",
        )
        self.assertIn(
            "generated-corpus phase hypothesis was not observed",
            "\n".join(reversed_reasons),
        )

    def test_alternating_phase_claim_requires_every_transition(self) -> None:
        complete = {
            "windows": [
                {"decision": "hold"},
                {"decision": "observe_slow"},
                {"decision": "observe_fast"},
                {"decision": "observe_slow"},
            ]
        }
        incomplete = {
            "windows": [
                {"decision": "hold"},
                {"decision": "observe_slow"},
                {"decision": "observe_fast"},
            ]
        }
        self.assertEqual(measure._validate_phase_history(complete, "alternating-regions"), [])
        self.assertTrue(measure._validate_phase_history(incomplete, "alternating-regions"))

    def test_document_jobs_are_catalogued_with_their_cache_seed(self) -> None:
        text = measure.PROBE_JOBS["text-prose"]
        markdown = measure.PROBE_JOBS["markdown-prose"]
        cached = measure.PROBE_JOBS["document-cache-hit"]

        self.assertEqual(text.argv[1], "text-prose")
        self.assertEqual(markdown.argv[1], "markdown-prose")
        self.assertTrue(cached.needs_snapshot)
        self.assertEqual(cached.snapshot_preparation_mode, "document-seed")

    def test_the_all_units_job_restores_what_its_seed_wrote(self) -> None:
        cached = measure.PROBE_JOBS["all-units-cache-hit"]

        self.assertEqual(cached.argv[1], "all-units-cache-hit")
        self.assertEqual(cached.start_state, "warm")
        self.assertTrue(cached.needs_snapshot)
        self.assertEqual(cached.snapshot_preparation_mode, "all-units-seed")

    def test_a_parallel_job_reports_no_blocked_time(self) -> None:
        # The failure this guards: getrusage sums CPU across threads, so a parallel walk
        # that keeps four cores busy for 1s reports 4s of CPU against 1s of wall. The
        # old clamp turned that into "blocked_ns: 0" and the ledger printed it under
        # "blocked (I/O+sched)" as though the walk had never waited on the filesystem.
        metrics = {"user_cpu_ns": 3_000_000_000, "system_cpu_ns": 1_000_000_000}
        measure.add_cpu_metrics(metrics, wall_ns=1_000_000_000, parallel_cpu=True)

        self.assertEqual(metrics["cpu_ns"], 4_000_000_000)
        self.assertIsNone(metrics["blocked_ns"])

    def test_a_serial_job_still_reports_blocked_time(self) -> None:
        metrics = {"user_cpu_ns": 200_000_000, "system_cpu_ns": 100_000_000}
        measure.add_cpu_metrics(metrics, wall_ns=1_000_000_000, parallel_cpu=False)

        self.assertEqual(metrics["cpu_ns"], 300_000_000)
        self.assertEqual(metrics["blocked_ns"], 700_000_000)

    def test_cpu_above_wall_withdraws_blocked_time_even_when_undeclared(self) -> None:
        # The safety net for a probe mode that becomes parallel without the catalogue
        # being updated: the sample itself proves more than one thread ran.
        metrics = {"user_cpu_ns": 900_000_000, "system_cpu_ns": 400_000_000}
        measure.add_cpu_metrics(metrics, wall_ns=1_000_000_000, parallel_cpu=False)

        self.assertIsNone(metrics["blocked_ns"])

    def test_every_job_that_walks_or_analyses_declares_parallel_cpu(self) -> None:
        # These are the jobs whose measured process runs the scan worker pool or the
        # content analyzer pool. Left undeclared, each would publish a zero.
        for job_id in (
            "aggregate-summary",
            "default-tree-first",
            "default-tree",
            "cold-scan-index",
            "cold-scan-producer",
            "warm-revalidate",
            "cold-snapshot-save",
            "content-basic",
            "code-sloc",
            "markdown-prose",
            "text-prose",
            "render-json",
            "render-json-string",
            "render-jsonl",
            "render-jsonl-string",
            "render-yaml",
            "render-yaml-string",
        ):
            with self.subTest(job=job_id):
                self.assertTrue(measure.PROBE_JOBS[job_id].parallel_cpu)

    @staticmethod
    def _samples(job: str, variant: str, values, warmup: bool = False):
        return [
            measure.Sample(
                variant=variant,
                job=job,
                ordinal=ordinal,
                warmup=warmup,
                valid=True,
                metrics={"wall_ns": value},
            )
            for ordinal, value in enumerate(values)
        ]

    @staticmethod
    def _qualification_samples(
        job: str,
        variant: str,
        wall_values,
        *,
        rss_multiplier: float = 1.0,
        policy_outcome: str = "fixed",
        policy_decisions=(),
    ):
        samples = []
        for ordinal, wall in enumerate(wall_values):
            metrics = {
                "wall_ns": wall,
                "component_ns": wall,
                "cpu_ns": 1_000,
                "user_cpu_ns": 500,
                "system_cpu_ns": 500,
                "peak_rss_bytes": round(1_000 * rss_multiplier),
                "major_faults": 0,
                "minor_faults": 100,
                "voluntary_context_switches": 100,
                "involuntary_context_switches": 100,
            }
            probe = {}
            if job == "adaptive-scan-index":
                probe = {
                    "scan_diagnostics": {
                        "worker_policy": {
                            "outcome": policy_outcome,
                            "windows": [{"decision": decision} for decision in policy_decisions],
                        }
                    }
                }
            samples.append(
                measure.Sample(
                    variant=variant,
                    job=job,
                    ordinal=ordinal,
                    warmup=False,
                    valid=True,
                    metrics=metrics,
                    probe=probe,
                )
            )
        return samples

    def test_noninferiority_contract_distinguishes_all_four_outcomes(self) -> None:
        self.assertEqual(
            measure._noninferiority_classification(-5.0, [-6.0, -4.0]),
            "superior",
        )
        self.assertEqual(
            measure._noninferiority_classification(1.0, [-1.0, 2.0]),
            "noninferior",
        )
        self.assertEqual(
            measure._noninferiority_classification(5.0, [4.0, 6.0]),
            "inferior",
        )
        self.assertEqual(
            measure._noninferiority_classification(3.0, [2.0, 4.0]),
            "inconclusive",
        )

    def test_resource_regression_rejects_a_faster_candidate(self) -> None:
        samples = self._qualification_samples("job", "control", [1_000] * 12)
        samples += self._qualification_samples("job", "candidate", [900] * 12, rss_multiplier=1.10)

        comparison = measure.paired_comparison(
            samples,
            job="job",
            control="control",
            candidate="candidate",
            campaign_stage="held-out",
            required_pairs=12,
        )

        self.assertEqual(comparison["metrics"]["wall_ns"]["noninferiority"], "superior")
        self.assertEqual(comparison["qualification"]["classification"], "inferior")
        self.assertFalse(comparison["qualification"]["confirmable"])
        self.assertIn("peak_rss_bytes exceeds", "\n".join(comparison["qualification"]["reasons"]))

    def test_missing_resource_field_makes_qualification_inconclusive(self) -> None:
        samples = self._samples("job", "control", [1_000] * 12)
        samples += self._samples("job", "candidate", [950] * 12)

        comparison = measure.paired_comparison(
            samples, job="job", control="control", candidate="candidate"
        )

        self.assertEqual(comparison["qualification"]["classification"], "inconclusive")
        self.assertIn("missing", "\n".join(comparison["qualification"]["reasons"]))

    def test_mixed_order_sensitivity_makes_adaptive_qualification_inconclusive(self) -> None:
        control = self._qualification_samples(
            "adaptive-scan-index",
            "control",
            [1_000] * 12,
            policy_outcome="held",
            policy_decisions=("hold", "observe_fast"),
        )
        # One identical-tree trial records the completion-order false negative.
        control[5].probe["scan_diagnostics"]["worker_policy"]["windows"].append(
            {"decision": "observe_slow"}
        )
        candidate = self._qualification_samples(
            "adaptive-scan-index",
            "candidate",
            [950] * 12,
            policy_outcome="fixed",
        )

        comparison = measure.paired_comparison(
            control + candidate,
            job="adaptive-scan-index",
            control="control",
            candidate="candidate",
            campaign_stage="held-out",
        )

        self.assertFalse(comparison["policy_stability"]["stable"])
        control_history = comparison["policy_stability"]["variants"]["control"]
        self.assertEqual(control_history["harmful_histories"], 0)
        self.assertEqual(control_history["order_sensitive_histories"], 1)
        self.assertEqual(comparison["qualification"]["classification"], "inconclusive")
        self.assertIn(
            "adaptive policy history is missing, structurally harmful, or unstable",
            "\n".join(comparison["qualification"]["reasons"]),
        )

    def test_reproducible_late_slow_history_is_sensitive_not_intrinsically_harmful(self) -> None:
        control = self._qualification_samples(
            "adaptive-scan-index",
            "control",
            [1_000] * 12,
            policy_outcome="held",
            policy_decisions=("hold", "observe_slow"),
        )
        candidate = self._qualification_samples(
            "adaptive-scan-index", "candidate", [990] * 12, policy_outcome="fixed"
        )

        comparison = measure.paired_comparison(
            control + candidate,
            job="adaptive-scan-index",
            control="control",
            candidate="candidate",
            campaign_stage="held-out",
            required_pairs=12,
        )

        history = comparison["policy_stability"]["variants"]["control"]
        self.assertTrue(comparison["policy_stability"]["stable"])
        self.assertEqual(history["harmful_histories"], 0)
        self.assertEqual(history["order_sensitive_histories"], 12)
        self.assertTrue(comparison["qualification"]["confirmable"])

    def test_held_out_qualification_requires_every_preregistered_pair_and_trace(self) -> None:
        control = self._qualification_samples("adaptive-scan-index", "control", [1_000] * 12)
        candidate = self._qualification_samples("adaptive-scan-index", "candidate", [950] * 12)
        candidate[-1].valid = False
        candidate[-1].reasons.append("fixture invalidation")

        comparison = measure.paired_comparison(
            control + candidate,
            job="adaptive-scan-index",
            control="control",
            candidate="candidate",
            campaign_stage="held-out",
            required_pairs=12,
        )

        self.assertFalse(comparison["policy_stability"]["stable"])
        self.assertEqual(
            comparison["policy_stability"]["variants"]["candidate"]["missing_histories"],
            1,
        )
        self.assertFalse(comparison["qualification"]["confirmable"])
        self.assertIn(
            "every fixed-N pair",
            "\n".join(comparison["qualification"]["reasons"]),
        )

    def test_complete_stable_held_out_evidence_is_confirmable(self) -> None:
        samples = self._qualification_samples("adaptive-scan-index", "control", [1_000] * 12)
        samples += self._qualification_samples("adaptive-scan-index", "candidate", [990] * 12)

        comparison = measure.paired_comparison(
            samples,
            job="adaptive-scan-index",
            control="control",
            candidate="candidate",
            campaign_stage="held-out",
            required_pairs=12,
        )

        self.assertTrue(comparison["policy_stability"]["stable"])
        self.assertEqual(comparison["qualification"]["classification"], "noninferior")
        self.assertTrue(comparison["qualification"]["confirmable"])

    def test_distribution_reports_median_and_spread(self) -> None:
        summary = measure.distribution([10, 20, 30, 40, 100])
        self.assertEqual(summary["count"], 5)
        self.assertEqual(summary["median"], 30)
        self.assertEqual(summary["min"], 10)
        self.assertEqual(summary["max"], 100)
        # MAD ignores the outlier that inflates stdev.
        self.assertLess(summary["mad"], summary["stdev"])

    def test_distribution_of_nothing_is_none(self) -> None:
        self.assertIsNone(measure.distribution([]))

    def test_a_real_improvement_is_significant(self) -> None:
        samples = self._samples("job", "control", [1000] * 12) + self._samples(
            "job", "candidate", [700] * 12
        )
        comparison = measure.paired_comparison(
            samples, job="job", control="control", candidate="candidate"
        )
        entry = comparison["metrics"]["wall_ns"]
        self.assertAlmostEqual(entry["median_change_pct"], -30.0, places=3)
        self.assertTrue(entry["significant"])
        self.assertTrue(ledger.verdict(comparison, invalid_samples=0)["accepted"])

    def test_pure_noise_is_not_significant(self) -> None:
        control = [1000, 1100, 900, 1050, 950, 1000, 1080, 920, 1010, 990, 1040, 960]
        candidate = [1010, 1090, 910, 1040, 960, 990, 1070, 930, 1000, 1000, 1030, 970]
        samples = self._samples("job", "control", control) + self._samples(
            "job", "candidate", candidate
        )
        comparison = measure.paired_comparison(
            samples, job="job", control="control", candidate="candidate"
        )
        decision = ledger.verdict(comparison, invalid_samples=0)
        self.assertFalse(decision["accepted"])

    def test_a_small_but_certain_win_is_still_rejected(self) -> None:
        # 1% with no variance at all: real, reproducible, and not worth complexity.
        samples = self._samples("job", "control", [1000] * 12) + self._samples(
            "job", "candidate", [990] * 12
        )
        comparison = measure.paired_comparison(
            samples, job="job", control="control", candidate="candidate"
        )
        decision = ledger.verdict(comparison, invalid_samples=0)
        self.assertFalse(decision["accepted"])
        self.assertIn("under the", decision["reason"])

    def test_a_regression_is_never_accepted(self) -> None:
        samples = self._samples("job", "control", [1000] * 12) + self._samples(
            "job", "candidate", [1400] * 12
        )
        comparison = measure.paired_comparison(
            samples, job="job", control="control", candidate="candidate"
        )
        self.assertFalse(ledger.verdict(comparison, invalid_samples=0)["accepted"])

    def test_warmups_and_invalid_samples_never_reach_the_comparison(self) -> None:
        samples = self._samples("job", "control", [1000] * 12)
        samples += self._samples("job", "candidate", [700] * 12)
        # A warmup that would look like a huge win, and an invalid one likewise.
        samples += self._samples("job", "candidate", [1], warmup=True)
        rogue = measure.Sample(
            variant="candidate",
            job="job",
            ordinal=99,
            warmup=False,
            valid=False,
            metrics={"wall_ns": 1},
        )
        samples.append(rogue)
        comparison = measure.paired_comparison(
            samples, job="job", control="control", candidate="candidate"
        )
        self.assertEqual(comparison["metrics"]["wall_ns"]["pairs"], 12)

    def test_too_few_pairs_yields_no_verdict(self) -> None:
        samples = self._samples("job", "control", [1000, 900]) + self._samples(
            "job", "candidate", [500, 450]
        )
        comparison = measure.paired_comparison(
            samples, job="job", control="control", candidate="candidate"
        )
        self.assertIsNone(comparison["metrics"]["wall_ns"])
        self.assertFalse(ledger.verdict(comparison, invalid_samples=0)["accepted"])

    def test_the_bootstrap_is_deterministic(self) -> None:
        values = [-0.10, -0.12, -0.05, -0.20, -0.08, -0.11, -0.09, -0.15]
        first = measure._bootstrap_median_interval(values)
        second = measure._bootstrap_median_interval(values)
        self.assertEqual(first, second)
        self.assertLess(first[0], statistics.median(values) + 1e-9)


class InconclusiveVerdictTests(unittest.TestCase):
    """A cell with an invalid sample is rerun whole, and the printed word has to say so.

    Exit code 3 enforced the rule while the printed verdict did not: a run whose
    quiet-host gate had invalidated samples still printed ACCEPT for the valid pairs
    that remained, and that word is what a person or an agent reads off the run.
    """

    JOB = "cold-scan-index"

    def _document(self, *, invalid: int = 0) -> dict:
        """A run whose surviving pairs are a clear -30% win, with ``invalid`` gated out."""
        samples = [
            measure.Sample(
                variant=variant,
                job=self.JOB,
                ordinal=ordinal,
                warmup=False,
                valid=True,
                metrics={"wall_ns": wall},
            )
            for ordinal in range(12)
            for variant, wall in (("control", 1_000), ("candidate", 700))
        ]
        # The gate marks a sample invalid in place; it is kept and counted, not replaced.
        for sample in [sample for sample in samples if sample.variant == "candidate"][:invalid]:
            sample.valid = False
            sample.reasons.append("quiet-host CPU busy exceeded 25.0% after the sample")
        document = {
            "started_utc": "2026-09-29T00:00:00Z",
            "note": "",
            "host": {
                "cpu_model": "Fixture CPU",
                "system": "Linux",
                "release": "6.0",
                "cpu_count": 4,
                "filesystem": "ext4",
            },
            "conditions": {
                "trials": 12,
                "warmups": 0,
                "schedule": "round-robin-by-ordinal-v1",
                "os_cache": "warm-steady",
            },
            "tree": {
                "label": "fixture",
                "root_id": "a" * 64,
                "counts": {"total": 10, "directories": 2, "files": 8},
                "sizes": {"apparent_bytes": 1024},
                "max_depth": 2,
            },
            "tree_mutated_during_run": [],
            "baseline_drift": [],
            "variant_order": ["control", "candidate"],
            "variants": {
                name: {"kind": "fdu-probe", "sha256": "b" * 64, "notes": ""}
                for name in ("control", "candidate")
            },
            "jobs": {self.JOB: {"start_state": "cold", "description": "fixture job"}},
            "samples": [sample.as_json() for sample in samples],
        }
        document["invalid_samples"] = sum(1 for sample in samples if not sample.valid)
        document["statistics"] = measure.summarize(document)
        return document

    def _comparison(self, document: dict) -> dict:
        return document["statistics"][self.JOB]["comparisons"]["candidate_vs_control"]

    def test_invalid_samples_make_the_verdict_inconclusive(self) -> None:
        document = self._document(invalid=2)
        comparison = self._comparison(document)
        # The ten surviving pairs alone clear the accept arithmetic, so a verdict that
        # could leave the count out would print ACCEPT here. It cannot.
        self.assertTrue(ledger.verdict(comparison, invalid_samples=0)["accepted"])
        with self.assertRaises(TypeError):
            ledger.verdict(comparison)

        invalid = ledger.job_invalid_samples(document["statistics"][self.JOB])
        decision = ledger.verdict(comparison, invalid_samples=invalid)

        self.assertEqual(invalid, 2)
        self.assertFalse(decision["accepted"])
        self.assertTrue(decision["inconclusive"])
        self.assertEqual(ledger.verdict_label(decision), "INCONCLUSIVE")
        self.assertEqual(decision["reason"], "2 invalid samples; rerun the cell whole")

    def test_one_invalid_sample_is_enough(self) -> None:
        document = self._document(invalid=1)
        decision = ledger.verdict(
            self._comparison(document),
            invalid_samples=ledger.job_invalid_samples(document["statistics"][self.JOB]),
        )
        self.assertEqual(ledger.verdict_label(decision), "INCONCLUSIVE")
        self.assertEqual(decision["reason"], "1 invalid sample; rerun the cell whole")

    def test_every_variant_of_the_job_counts(self) -> None:
        # A sweep's third arm shares the interleaved cell, so its invalid sample counts
        # against the pair that does not include it.
        statistics_for_job = {
            "variants": {
                "control": {"invalid": 0},
                "candidate": {"invalid": 0},
                "four_threads": {"invalid": 1},
            }
        }
        self.assertEqual(ledger.job_invalid_samples(statistics_for_job), 1)
        self.assertEqual(ledger.job_invalid_samples({"variants": {"control": {}}}), 0)

    def test_the_rendered_report_prints_inconclusive(self) -> None:
        text = ledger.render(self._document(invalid=2))

        self.assertIn(
            "**Verdict on wall time: INCONCLUSIVE** — 2 invalid samples; rerun the cell whole",
            text,
        )
        self.assertNotIn("Verdict on wall time: ACCEPT", text)
        self.assertIn("The cell is inconclusive; rerun it whole.", text)

    def test_the_console_headline_prints_inconclusive(self) -> None:
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            realtree_cli._print_headline(self._document(invalid=2))

        text = output.getvalue()
        self.assertIn(
            "candidate_vs_control: INCONCLUSIVE — 2 invalid samples; rerun the cell whole", text
        )
        self.assertIn("(n=10, invalid=2)", text)
        self.assertNotIn("ACCEPT", text)

    def test_a_clean_run_is_unchanged(self) -> None:
        document = self._document()
        decision = ledger.verdict(
            self._comparison(document),
            invalid_samples=ledger.job_invalid_samples(document["statistics"][self.JOB]),
        )
        self.assertTrue(decision["accepted"])
        self.assertFalse(decision["inconclusive"])
        self.assertEqual(ledger.verdict_label(decision), "ACCEPT")

        self.assertIn("**Verdict on wall time: ACCEPT** — -30.00% median", ledger.render(document))
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            realtree_cli._print_headline(document)
        self.assertIn("candidate_vs_control: ACCEPT — -30.00% median", output.getvalue())
        self.assertIn("(n=12)", output.getvalue())
        self.assertNotIn("invalid", output.getvalue())

    def test_the_rendered_report_warns_when_rss_or_cpu_regresses(self) -> None:
        document = self._document(invalid=0)
        comp = document["statistics"]["cold-scan-index"]["comparisons"]["candidate_vs_control"]
        comp["decision"] = {
            "accepted": True,
            "inconclusive": False,
            "reason": "-10.00% median, 95% CI [-12.00%, -8.00%]",
        }
        comp["metrics"]["peak_rss_bytes"] = {
            "median_change_pct": 14.5,
            "ci95_change_pct": [10.0, 18.0],
            "pairs": 12,
        }
        comp["metrics"]["cpu_ns"] = {
            "median_change_pct": 6.2,
            "ci95_change_pct": [3.1, 9.4],
            "pairs": 12,
        }
        rendered = ledger.render(document)
        self.assertIn("**Secondary metric warning:**", rendered)
        self.assertIn("peak RSS regressed +14.50% [+10.00%, +18.00%]", rendered)
        self.assertIn("CPU total regressed +6.20% [+3.10%, +9.40%]", rendered)

    def test_a_clean_rejection_still_reads_reject(self) -> None:
        comparison = self._comparison(self._document())
        comparison["metrics"]["wall_ns"]["passes_acceptance"] = False
        decision = ledger.verdict(comparison, invalid_samples=0)
        self.assertEqual(ledger.verdict_label(decision), "REJECT")

    def test_measure_still_exits_3_and_says_why(self) -> None:
        scratch = Path(tempfile.mkdtemp(prefix="fdu-realtree-inconclusive-"))
        self.addCleanup(shutil.rmtree, scratch, ignore_errors=True)
        root = scratch / "tree"
        root.mkdir()
        argv = [
            "measure",
            "--root",
            str(root),
            "--label",
            "fixture",
            "--variant",
            f"control={sys.executable}",
            "--variant",
            f"candidate={sys.executable}",
            "--scratch",
            str(scratch / "scratch"),
            "--output-dir",
            str(scratch / "results"),
            "--name",
            "fixture",
        ]
        for invalid, expected_code, expected_word in ((2, 3, "INCONCLUSIVE"), (0, 0, "ACCEPT")):
            with self.subTest(invalid=invalid):
                stdout, stderr = io.StringIO(), io.StringIO()
                with (
                    mock.patch.object(measure, "run", return_value=self._document(invalid=invalid)),
                    contextlib.redirect_stdout(stdout),
                    contextlib.redirect_stderr(stderr),
                ):
                    code = realtree_cli.main(argv)
                self.assertEqual(code, expected_code)
                self.assertIn(f"candidate_vs_control: {expected_word} —", stdout.getvalue())
                if invalid:
                    self.assertIn("the cell is inconclusive", stderr.getvalue())
                    self.assertNotIn("ACCEPT", stdout.getvalue())


class HostRegimeTests(unittest.TestCase):
    def test_cancelled_spawn_reaps_even_when_interrupted_join_reports_stopped(self) -> None:
        process = mock.Mock(pid=12345, returncode=None)
        interrupted = KeyboardInterrupt()
        waiter = mock.Mock()
        waiter.is_alive.return_value = False
        waiter.join.side_effect = [interrupted, None]
        completed = mock.Mock()
        events = []
        completed.is_set.side_effect = lambda: "completed" in events
        completed.set.side_effect = lambda: events.append("completed")

        def reap(pid, flags):
            events.append("reaped")
            return pid, 9, None

        native_os = SimpleNamespace(
            name="posix",
            wait4=mock.Mock(side_effect=reap),
            waitstatus_to_exitcode=lambda status: -9,
        )

        def finish_reaping() -> None:
            if completed.wait.call_count == 1:
                raise KeyboardInterrupt()
            self.assertEqual(events, ["killed"])
            invocation = thread.call_args.kwargs
            invocation["target"](*invocation["args"])

        completed.wait.side_effect = finish_reaping
        with (
            mock.patch.object(
                tempfile, "TemporaryDirectory", return_value=contextlib.nullcontext("/unused")
            ),
            mock.patch.object(Path, "open", side_effect=lambda *args, **kwargs: io.BytesIO()),
            mock.patch.object(measure, "os", native_os),
            mock.patch.object(measure.subprocess, "Popen", return_value=process),
            mock.patch.object(measure.threading, "Thread", return_value=waiter) as thread,
            mock.patch.object(measure.threading, "Event", return_value=completed),
            mock.patch.object(
                measure, "_kill_group", side_effect=lambda child: events.append("killed")
            ) as kill,
        ):
            with self.assertRaises(KeyboardInterrupt) as raised:
                measure._spawn(["/fixture-probe"], timeout_seconds=5)

        self.assertIs(raised.exception, interrupted)
        kill.assert_called_once_with(process)
        native_os.wait4.assert_called_once_with(process.pid, 0)
        process.wait.assert_not_called()
        self.assertEqual(events, ["killed", "reaped", "completed"])
        self.assertEqual(process.returncode, -9)

    def test_interrupted_wait_state_allocation_precedes_process_launch(self) -> None:
        native_os = SimpleNamespace(name="posix", wait4=mock.Mock())
        with (
            mock.patch.object(measure, "os", native_os),
            mock.patch.object(measure, "_WaitState", side_effect=KeyboardInterrupt()),
            mock.patch.object(measure.subprocess, "Popen") as launch,
        ):
            with self.assertRaises(KeyboardInterrupt):
                measure._spawn(["/fixture-probe"], timeout_seconds=5)
        launch.assert_not_called()

    def test_failed_waiter_setup_still_reaps_the_launched_child(self) -> None:
        setups = (
            ("construct", KeyboardInterrupt()),
            ("start", RuntimeError("can't start new thread")),
            ("start", KeyboardInterrupt()),
        )
        for phase, error in setups:
            with self.subTest(phase=phase, error=type(error).__name__):
                process = mock.Mock(pid=12345, returncode=None)
                waiter = mock.Mock()
                waiter.start.side_effect = error
                native_os = SimpleNamespace(
                    name="posix",
                    wait4=mock.Mock(return_value=(process.pid, 9, None)),
                    waitstatus_to_exitcode=lambda status: -9,
                )
                with (
                    mock.patch.object(
                        tempfile, "TemporaryDirectory", return_value=contextlib.nullcontext("/unused")
                    ),
                    mock.patch.object(Path, "open", side_effect=lambda *args, **kwargs: io.BytesIO()),
                    mock.patch.object(measure, "os", native_os),
                    mock.patch.object(measure.subprocess, "Popen", return_value=process),
                    mock.patch.object(
                        measure.threading,
                        "Thread",
                        return_value=waiter,
                        side_effect=error if phase == "construct" else None,
                    ) as thread,
                    mock.patch.object(measure, "_kill_group") as kill,
                ):
                    with self.assertRaises(type(error)) as raised:
                        measure._spawn(["/fixture-probe"], timeout_seconds=5)
                    if phase == "start":
                        # A waiter whose OS thread did start may reach its target late.
                        invocation = thread.call_args.kwargs
                        invocation["target"](*invocation["args"])

                self.assertIs(raised.exception, error)
                kill.assert_called_once_with(process)
                native_os.wait4.assert_called_once_with(process.pid, 0)
                self.assertEqual(process.returncode, -9)

    def test_spawn_applies_only_explicit_environment_overrides(self) -> None:
        result = measure._spawn(
            [
                sys.executable,
                "-c",
                "import os; print(os.environ.get('FDU_FIXTURE', 'missing'))",
            ],
            timeout_seconds=5,
            environment_overrides={"FDU_FIXTURE": "present"},
        )

        self.assertEqual(result["exit_code"], 0)
        self.assertEqual(result["stdout"], b"present\n")

    def test_held_out_measurement_rejects_an_uncontrolled_host(self) -> None:
        with self.assertRaisesRegex(measure.MeasureError, "held-out evidence"):
            measure.run(
                root=Path("/does/not-matter"),
                label="fixture",
                variants=[measure.Variant("control", Path("/bin/true"))],
                jobs=[measure.PROBE_JOBS["cold-scan-index"]],
                trials=1,
                warmups=0,
                scratch=Path("/does/not-matter-either"),
                campaign_stage="held-out",
                host_regime="uncontrolled",
            )

    def test_quiet_host_rejects_pressure_at_either_sample_boundary(self) -> None:
        regime = measure.HostRegime(name="quiet", initial={})

        reasons = measure._host_pressure_reasons(
            regime,
            {
                "system": "Darwin",
                "cpu_busy_pct": measure.QUIET_MAX_CPU_BUSY_PCT + 0.01,
                "power_source": "AC",
                "thermal_pressure": "normal",
            },
            {
                "system": "Darwin",
                "cpu_busy_pct": 0.01,
                "power_source": "AC",
                "thermal_pressure": "normal",
            },
        )

        self.assertEqual(len(reasons), 1)
        self.assertIn("before the sample", reasons[0])

    def test_controlled_host_rejects_load_beyond_the_predeclared_envelope(self) -> None:
        regime = measure.HostRegime(name="controlled-interactive", initial={}, load_workers=2)
        within = {
            "controlled_load_alive": True,
            "cpu_busy_pct": 40.0,
            "logical_cpu_count": 10,
            "power_source": "AC",
            "system": "Darwin",
            "thermal_pressure": "normal",
        }
        excess = {**within, "cpu_busy_pct": 46.0}

        self.assertEqual(measure._host_pressure_reasons(regime, within, within), [])
        reasons = measure._host_pressure_reasons(regime, within, excess)
        self.assertEqual(len(reasons), 1)
        self.assertIn("synthetic-load envelope", reasons[0])

    def test_controlled_load_lifecycle_is_observable(self) -> None:
        quiet = {
            "controlled_load_alive": None,
            "cpu_busy_pct": 0.0,
            "load_1m": 0.0,
            "load_1m_per_cpu": 0.0,
            "load_5m": 0.0,
            "load_15m": 0.0,
            "system": "Darwin",
            "unavailable_reason": None,
        }
        with mock.patch("benchmarks.realtree.measure._host_pressure_snapshot", return_value=quiet):
            with measure._host_regime("controlled-interactive", 1) as regime:
                process = regime.process
                self.assertEqual(regime.load_workers, 1)
                self.assertTrue(regime.load_alive())

        self.assertIsNotNone(process)
        self.assertIsNotNone(process.poll())

    def test_darwin_cpu_pressure_uses_a_short_counter_delta(self) -> None:
        with (
            mock.patch.object(
                measure,
                "_darwin_cpu_ticks",
                side_effect=[((100, 50, 850, 0), None), ((125, 75, 900, 0), None)],
            ),
            mock.patch.object(measure.time, "sleep") as sleep,
        ):
            busy, reason = measure._darwin_cpu_busy_pct()

        self.assertEqual(busy, 50.0)
        self.assertIsNone(reason)
        sleep.assert_called_once_with(measure.HOST_CPU_BOUNDARY_INTERVAL_SECONDS)


    def test_linux_cpu_pressure_uses_a_short_proc_stat_delta(self) -> None:
        # user, nice, system, idle, iowait, irq, softirq, steal
        first = (100, 0, 50, 800, 10, 0, 0, 0)
        second = (110, 0, 60, 860, 20, 0, 0, 10)
        with (
            mock.patch.object(
                measure, "_linux_cpu_ticks", side_effect=[(first, None), (second, None)]
            ),
            mock.patch.object(measure.time, "sleep") as sleep,
        ):
            busy, reason = measure._linux_cpu_busy_pct()

        # 40 busy ticks (iowait and steal included) out of 100.
        self.assertEqual(busy, 40.0)
        self.assertIsNone(reason)
        sleep.assert_called_once_with(measure.HOST_CPU_BOUNDARY_INTERVAL_SECONDS)

    def test_linux_quiet_cell_ignores_the_benchmarks_own_load_average(self) -> None:
        """Load average remembers the previous samples; CPU occupancy does not."""
        regime = measure.HostRegime(name="quiet", initial={})
        after_own_work = {"system": "Linux", "load_1m_per_cpu": 0.9, "cpu_busy_pct": 2.0}
        busy = {**after_own_work, "cpu_busy_pct": measure.QUIET_MAX_CPU_BUSY_PCT + 0.01}

        self.assertEqual(
            measure._host_pressure_reasons(regime, after_own_work, after_own_work), []
        )
        reasons = measure._host_pressure_reasons(regime, after_own_work, busy)
        self.assertEqual(len(reasons), 1)
        self.assertIn("CPU busy exceeded", reasons[0])
        self.assertIn("after the sample", reasons[0])

    def test_linux_quiet_cell_refuses_an_unreadable_cpu_counter(self) -> None:
        regime = measure.HostRegime(name="quiet", initial={})
        unreadable = {"system": "Linux", "load_1m_per_cpu": 0.0, "cpu_busy_pct": None}

        reasons = measure._host_pressure_reasons(regime, unreadable, unreadable)
        self.assertEqual(len(reasons), 2)
        self.assertTrue(all("occupancy was unavailable" in reason for reason in reasons))

    @unittest.skipUnless(sys.platform.startswith("linux"), "reads /proc/stat")
    def test_linux_cpu_ticks_parse_the_live_aggregate_line(self) -> None:
        ticks, reason = measure._linux_cpu_ticks()

        self.assertIsNone(reason)
        self.assertEqual(len(ticks), 8)


    def test_a_peak_rss_inherited_from_the_harness_is_withheld(self) -> None:
        usage = SimpleNamespace(
            ru_maxrss=58_000,
            ru_utime=0.0,
            ru_stime=0.0,
            ru_majflt=0,
            ru_minflt=0,
            ru_inblock=0,
            ru_oublock=0,
            ru_nvcsw=0,
            ru_nivcsw=0,
        )
        with mock.patch.object(measure.sys, "platform", "linux"):
            censored = measure._resources_from_wait4(usage, rss_floor=60_000 * 1024)
            measured = measure._resources_from_wait4(usage, rss_floor=40_000 * 1024)
            unbounded = measure._resources_from_wait4(usage)

        self.assertIsNone(censored["peak_rss_bytes"])
        self.assertEqual(measured["peak_rss_bytes"], 58_000 * 1024)
        self.assertEqual(unbounded["peak_rss_bytes"], 58_000 * 1024)

    @unittest.skipUnless(sys.platform.startswith("linux"), "reads /proc/self/status")
    def test_linux_rss_floor_is_this_processs_high_water_mark(self) -> None:
        floor = measure._inherited_rss_floor_bytes()

        self.assertIsInstance(floor, int)
        self.assertGreater(floor, 0)
        spawned = measure._spawn(["/bin/true"], timeout_seconds=10)
        self.assertEqual(spawned["peak_rss_floor_bytes"] >= floor, True)
        self.assertIsNone(spawned["resources"]["peak_rss_bytes"])

    def test_rss_floor_is_absent_where_exec_does_not_inherit_it(self) -> None:
        with mock.patch.object(measure.sys, "platform", "darwin"):
            self.assertIsNone(measure._inherited_rss_floor_bytes())


class ProfileParsingTests(unittest.TestCase):
    SAMPLE = """
Call graph:
    100 start  (in dyld) + 1  [0x1]
      100 main  (in probe) + 2  [0x2]
        70 walk  (in probe) + 3  [0x3]
        + 50 fstatat  (in libsystem) + 4  [0x4]
        + 10 malloc  (in libsystem) + 5  [0x5]
        30 build_index  (in probe) + 6  [0x6]
"""

    def test_self_time_excludes_children(self) -> None:
        parsed = profile.parse(self.SAMPLE)
        by_symbol = {entry["symbol"]: entry["samples"] for entry in parsed["self_time"]}
        # walk had 70 inclusive with 60 in children, so 10 is its own.
        self.assertEqual(by_symbol["walk"], 10)
        self.assertEqual(by_symbol["fstatat"], 50)
        self.assertEqual(by_symbol["build_index"], 30)
        # start and main are pure pass-through frames and hold no self time.
        self.assertNotIn("start", by_symbol)
        self.assertEqual(parsed["total_samples"], 100)

    def test_percentages_sum_to_one_hundred(self) -> None:
        parsed = profile.parse(self.SAMPLE)
        self.assertAlmostEqual(
            sum(entry["percent"] for entry in parsed["self_time"]), 100.0, places=1
        )

    def test_counter_report_is_structured_without_raw_text(self) -> None:
        parsed = profile.parse_counter_report(
            "[filesystem operations]\n"
            "  directory opens             17\n\n"
            "[adaptive scan policy]\n"
            "  reserve expansions           1\n"
        )

        self.assertEqual(parsed["groups"]["filesystem operations"]["directory opens"], 17)
        self.assertEqual(parsed["groups"]["adaptive scan policy"]["reserve expansions"], 1)
        self.assertIsNone(parsed["unavailable_reason"])

    def test_profile_command_redacts_subject_and_snapshot_paths(self) -> None:
        shown = profile._redacted_command(
            [
                "/tmp/bin/perf_probe",
                "scan-index",
                "--root",
                "/private/subject",
                "--snapshot",
                "/private/snapshot.fdu",
                "--repeat",
                "4",
            ],
            Path("/tmp/bin/perf_probe"),
        )

        self.assertEqual(
            shown,
            [
                "{binary}",
                "scan-index",
                "--root",
                "{root}",
                "--snapshot",
                "{snapshot}",
                "--repeat",
                "4",
            ],
        )

    def test_profile_command_labels_counter_free_oracle_free_attribution(self) -> None:
        command = profile._profile_command(
            ["/tmp/bin/perf_probe", "scan-index", "--root", "/private/subject"],
            repeat=4,
            oracle_enabled=False,
        )
        environment = profile._profile_environment(counters_enabled=False)

        self.assertEqual(command[-3:], ["--no-oracle", "--repeat", "4"])
        self.assertEqual(environment["FDU_COUNTERS"], "0")

    def test_profile_command_does_not_duplicate_no_oracle(self) -> None:
        command = profile._profile_command(
            ["perf_probe", "scan-index", "--no-oracle"],
            repeat=2,
            oracle_enabled=False,
        )

        self.assertEqual(command.count("--no-oracle"), 1)

    def test_profile_command_rejects_an_unlabelled_disabled_oracle(self) -> None:
        with self.assertRaisesRegex(profile.ProfileError, "oracle disabled"):
            profile._profile_command(
                ["perf_probe", "scan-index", "--no-oracle"],
                repeat=2,
                oracle_enabled=True,
            )

    def test_layers_partition_the_samples(self) -> None:
        parsed = profile.parse(self.SAMPLE)
        self.assertEqual(
            sum(layer["samples"] for layer in parsed["by_layer"]),
            parsed["total_samples"],
        )

    def test_layers_recognize_current_and_legacy_engine_symbols(self) -> None:
        for module in ("scan", "index", "snapshot", "content"):
            for crate, mangled_crate in (("fdu", "3fdu"), ("fdu_core", "8fdu_core")):
                for symbol in (
                    f"{crate}::{module}::worker",
                    f"_RNvNtC0{mangled_crate}{len(module)}{module}6worker",
                ):
                    with self.subTest(symbol=symbol):
                        layers = profile._layers(Counter({symbol: 7}), 7)
                        self.assertEqual(
                            layers,
                            [{"layer": f"fdu::{module}", "samples": 7, "percent": 100.0}],
                        )

    def test_layers_recognize_bulk_metadata_and_preserve_helper_precedence(self) -> None:
        cases = {
            "getattrlistbulk": "kernel/syscall",
            "__getattrlistbulk": "kernel/syscall",
            "malloc": "allocator",
            "std::path::Components::next": "path",
            "perf_probe::summarize_index<fdu_core::index::Index>": "probe/oracle",
        }
        for symbol, expected in cases.items():
            with self.subTest(symbol=symbol):
                self.assertEqual(profile._layers(Counter({symbol: 3}), 3)[0]["layer"], expected)

    def test_empty_input_does_not_divide_by_zero(self) -> None:
        parsed = profile.parse("no frames here")
        self.assertEqual(parsed["self_time"], [])
        self.assertEqual(parsed["total_samples"], 1)


MOUNTINFO = """\
25 30 0:23 / /sys rw,nosuid,nodev,noexec,relatime shared:7 - sysfs sysfs rw
26 30 0:5 / /proc rw,nosuid,nodev,noexec,relatime shared:14 - proc proc rw
30 1 253:0 / / rw,relatime shared:1 - ext4 /dev/vda1 rw,errors=remount-ro
36 30 8:1 / /mnt rw,noatime - ext3 /dev/sdb1 rw
41 30 0:38 / /tmp rw,nosuid,nodev shared:22 - tmpfs tmpfs rw,nr_inodes=1048576
"""

DARWIN_MOUNT = """\
/dev/disk3s1s1 on / (apfs, sealed, local, read-only, journaled)
devfs on /dev (devfs, local, nobrowse)
/dev/disk3s5 on /System/Volumes/Data (apfs, local, journaled, nobrowse)
/dev/disk5s1 on /Volumes/ramdisk (hfs, local, nodev, nosuid)
"""

CPUINFO = """\
processor\t: 0
vendor_id\t: GenuineIntel
model name\t: Intel(R) Xeon(R) CPU E5-2680 v4 @ 2.40GHz
flags\t\t: fpu vme de pse tsc msr hypervisor lahf_lm
"""

MEMINFO = """\
MemTotal:       16316108 kB
MemFree:          123456 kB
"""


class TailSpreadTests(unittest.TestCase):
    """The median is what the rule reads; the tail is what a person waits through."""

    def test_the_spread_is_the_tail_over_the_middle(self) -> None:
        # Ten quick samples and two slow ones: the median barely moves and the tail
        # doubles, which is the index tier's measured shape in miniature.
        values = [100] * 10 + [200, 300]
        summary = measure.distribution(values)
        self.assertEqual(summary["median"], 100)
        self.assertEqual(summary["p95"], 200)
        self.assertEqual(summary["p95_over_median"], 2.0)

    def test_a_steady_run_reports_a_spread_of_one(self) -> None:
        self.assertEqual(measure.distribution([50] * 12)["p95_over_median"], 1.0)

    def test_a_zero_median_reports_no_spread_rather_than_dividing(self) -> None:
        self.assertIsNone(measure.distribution([0, 0, 0])["p95_over_median"])

    def test_the_spread_does_not_disturb_the_median_the_verdict_uses(self) -> None:
        values = [100] * 10 + [200, 300]
        self.assertEqual(measure.distribution(values)["median"], statistics.median(values))


class OracleSelectionTests(unittest.TestCase):
    """A tier that keeps no index still faces an oracle, just a different one."""

    def _fingerprint(self):
        return {
            "counts": {"directories": 11, "total": 111, "files": 100, "other": 0, "symlinks": 0},
            "sizes": {"apparent_bytes": 4096, "allocated_bytes": 8192},
            "newest_file_mtime_ns": 1234,
            "engine_digest": "d" * 64,
        }

    def _summary(self, **overrides):
        summary = {
            # An aggregate summary describes descendants; the fingerprint counts the root.
            "dirs": 10,
            "files": 100,
            "apparent_bytes": 4096,
            "allocated_bytes": 8192,
            "newest_file_mtime_ns": 1234,
            "engine_digest": None,
        }
        summary.update(overrides)
        return summary

    def test_the_root_offset_is_part_of_the_contract(self) -> None:
        self.assertIsNone(tree.probe_tallies_agree(self._fingerprint(), self._summary()))
        # And the index oracle rightly rejects the same summary, which is why the
        # aggregate tier needed its own rather than a relaxed flag.
        self.assertIsNotNone(tree.probe_agrees(self._fingerprint(), self._summary()))

    def test_a_wrong_tally_is_caught(self) -> None:
        for field, wrong in (
            ("files", 99),
            ("dirs", 9),
            ("apparent_bytes", 4095),
            ("allocated_bytes", 1),
            ("newest_file_mtime_ns", 0),
        ):
            with self.subTest(field=field):
                disagreement = tree.probe_tallies_agree(
                    self._fingerprint(), self._summary(**{field: wrong})
                )
                self.assertIsNotNone(disagreement)
                self.assertIn(field, disagreement)

    def test_a_tier_with_no_index_may_not_claim_a_digest(self) -> None:
        # Guards the regression where a future mode reports a stale digest and passes.
        disagreement = tree.probe_tallies_agree(
            self._fingerprint(), self._summary(engine_digest="d" * 64)
        )
        self.assertIsNotNone(disagreement)
        self.assertIn("retains no index", disagreement)

    def test_every_job_declares_a_known_oracle(self) -> None:
        for job_id, job in measure.PROBE_JOBS.items():
            with self.subTest(job=job_id):
                self.assertIn(job.oracle, measure._ORACLES)

    def test_only_jobs_that_cannot_offer_a_digest_use_the_weaker_oracle(self) -> None:
        # The weaker check is for jobs that structurally cannot offer a digest, not a
        # convenience for a job whose digest is inconvenient. The aggregate tier retains
        # no index; the default-command jobs consume theirs inside `prepare_report`, which
        # never returns it -- and measuring a different entry point to get a digest would
        # stop measuring the command. The several-root door consumes them inside
        # `prepare_roots_report` the same way.
        weaker = {job_id for job_id, job in measure.PROBE_JOBS.items() if job.oracle == "tallies"}
        self.assertEqual(
            weaker,
            {
                "aggregate-summary",
                "default-tree-first",
                "default-tree",
                "roots-default-tree",
                "roots-summary",
            },
        )

    def test_the_default_command_is_measured_first_run_and_repeated(self) -> None:
        # The two defects found in the PR #38 review are properties of the repeated run:
        # a snapshot that exists and is rewritten anyway. A job that emptied the path each
        # trial would measure the first run only and could never see either. The default
        # command no longer writes one, so a writing job prepares it.
        first, repeated = measure.PROBE_JOBS["default-tree-first"], measure.PROBE_JOBS["default-tree"]
        self.assertTrue(first.writes_snapshot)
        self.assertFalse(first.needs_snapshot)
        self.assertTrue(repeated.needs_snapshot)
        self.assertFalse(repeated.writes_snapshot)
        self.assertEqual(repeated.snapshot_preparation_mode, "cold-open-save")
        self.assertEqual(first.argv, repeated.argv)


class HostFactsTests(unittest.TestCase):
    """The regime axes a measurement means nothing without.

    Every one of these readers was Darwin-only or absent, so all nine Linux artifacts in
    the record carry `host_cpu: Linux`, no memory and no filesystem, and no artifact on
    any platform records whether its host was a guest -- which is the axis that decides
    what a cold sample can mean.
    """

    def test_the_filesystem_reported_is_the_one_the_subject_sits_on(self) -> None:
        # The bug this replaces looked for the literal " on / " and so answered for the
        # root filesystem wherever the tree actually lived. A subject under /tmp on
        # tmpfs measured as ext4 is a metadata timing attributed to the wrong device.
        self.assertEqual(measure.parse_linux_filesystem(MOUNTINFO, "/tmp/fdu/tree"), "tmpfs")
        self.assertEqual(measure.parse_linux_filesystem(MOUNTINFO, "/home/user/src"), "ext4")
        self.assertEqual(measure.parse_linux_filesystem(MOUNTINFO, "/"), "ext4")

    def test_a_mount_line_without_optional_fields_still_parses(self) -> None:
        # The optional-field group before the "-" is variable in length and often empty,
        # so the type has to be read relative to the separator, never from a fixed index.
        self.assertEqual(measure.parse_linux_filesystem(MOUNTINFO, "/mnt/data"), "ext3")

    def test_a_mount_point_is_not_a_string_prefix(self) -> None:
        mountinfo = MOUNTINFO + "42 30 0:39 / /var rw - xfs /dev/sdc1 rw\n"
        self.assertEqual(measure.parse_linux_filesystem(mountinfo, "/variable/thing"), "ext4")
        self.assertEqual(measure.parse_linux_filesystem(mountinfo, "/var/log"), "xfs")

    def test_the_darwin_reader_uses_the_same_longest_match(self) -> None:
        self.assertEqual(
            measure.parse_darwin_filesystem(DARWIN_MOUNT, "/System/Volumes/Data/Users/x"),
            "apfs",
        )
        self.assertEqual(
            measure.parse_darwin_filesystem(DARWIN_MOUNT, "/Volumes/ramdisk/tree"), "hfs"
        )
        self.assertEqual(measure.parse_darwin_filesystem(DARWIN_MOUNT, "/usr/share"), "apfs")

    def test_the_cpu_model_is_read_rather_than_left_as_the_kernel_name(self) -> None:
        self.assertEqual(
            measure.parse_linux_cpu_model(CPUINFO),
            "Intel(R) Xeon(R) CPU E5-2680 v4 @ 2.40GHz",
        )

    def test_an_unnamed_cpu_is_none_rather_than_a_guess(self) -> None:
        self.assertIsNone(measure.parse_linux_cpu_model("processor\t: 0\nBogoMIPS\t: 50.00\n"))

    def test_memory_is_converted_out_of_the_kibibytes_meminfo_reports(self) -> None:
        self.assertEqual(measure.parse_linux_memory_bytes(MEMINFO), 16316108 * 1024)

    def test_missing_memory_is_none(self) -> None:
        self.assertIsNone(measure.parse_linux_memory_bytes("MemFree: 1 kB\n"))

    def test_the_hypervisor_flag_is_read_from_the_first_core(self) -> None:
        self.assertIn("hypervisor", measure.parse_linux_cpu_flags(CPUINFO))
        self.assertNotIn(
            "hypervisor", measure.parse_linux_cpu_flags(CPUINFO.replace(" hypervisor", ""))
        )

    def test_host_facts_reports_a_virtualization_verdict(self) -> None:
        # Empty is allowed -- "undetermined" and "bare metal" are different claims -- but
        # anything else must be one of the two the guide's regime table names.
        facts = measure.host_facts()
        self.assertIn(
            facts["virtualization"], {"", measure.VIRTUALIZED, measure.BARE_METAL}
        )


class ScheduleTests(unittest.TestCase):
    def _variants(self, count: int):
        return [measure.Variant(name=f"v{index}", path=Path(__file__)) for index in range(count)]

    def test_every_variant_runs_at_every_ordinal(self) -> None:
        variants = self._variants(3)
        jobs = [measure.PROBE_JOBS["cold-scan-index"]]
        schedule = measure._interleave(variants, jobs, trials=5, warmups=2)
        self.assertEqual(len(schedule), 3 * 7)
        for ordinal in range(-2, 5):
            at_ordinal = {
                variant.name for variant, _job, position, _warmup in schedule if position == ordinal
            }
            self.assertEqual(at_ordinal, {"v0", "v1", "v2"})

    def test_variant_order_alternates_so_neither_is_always_first(self) -> None:
        variants = self._variants(2)
        jobs = [measure.PROBE_JOBS["cold-scan-index"]]
        schedule = measure._interleave(variants, jobs, trials=4, warmups=0)
        first_at = [
            [variant.name for variant, _job, position, _warmup in schedule if position == ordinal][
                0
            ]
            for ordinal in range(4)
        ]
        self.assertEqual(len(set(first_at)), 2, "one variant always ran first")

    def test_warmups_are_flagged(self) -> None:
        schedule = measure._interleave(
            self._variants(1), [measure.PROBE_JOBS["cold-scan-index"]], trials=3, warmups=2
        )
        self.assertEqual(sum(1 for *_rest, warmup in schedule if warmup), 2)


class ArgumentExpansionTests(unittest.TestCase):
    def test_placeholders_expand_and_extra_flags_append(self) -> None:
        expanded = measure._expand(
            ("{binary}", "scan-index", "--root", "{root}"),
            binary=Path("/bin/probe"),
            root=Path("/tmp/tree"),
            snapshot=None,
            extra=["--threads", "4"],
        )
        self.assertEqual(
            expanded, ["/bin/probe", "scan-index", "--root", "/tmp/tree", "--threads", "4"]
        )

    def test_a_missing_snapshot_is_an_error_not_an_empty_string(self) -> None:
        with self.assertRaises(measure.MeasureError):
            measure._expand(
                ("{binary}", "--snapshot", "{snapshot}"),
                binary=Path("/bin/probe"),
                root=Path("/tmp/tree"),
                snapshot=None,
            )

    def test_an_unknown_placeholder_is_rejected(self) -> None:
        with self.assertRaises(measure.MeasureError):
            measure._expand(
                ("{binary}", "{nonsense}"),
                binary=Path("/bin/probe"),
                root=Path("/tmp/tree"),
                snapshot=None,
            )


class HostPressureOptimizationTests(unittest.TestCase):
    def test_ungated_pressure_snapshot_skips_cpu_sleep_and_power_queries(self) -> None:
        regime = measure.HostRegime(
            name="uncontrolled",
            initial={"power_source": "AC", "thermal_pressure": "normal"},
        )
        with (
            mock.patch.object(measure, "_cpu_busy_pct", side_effect=AssertionError("must not sleep")),
            mock.patch.object(
                measure, "_darwin_power_source", side_effect=AssertionError("must not shell out")
            ),
            mock.patch.object(
                measure, "_darwin_thermal_pressure", side_effect=AssertionError("must not shell out")
            ),
        ):
            snap = measure._host_pressure_snapshot(
                regime, measure_cpu=False, query_power_thermal=False
            )

        self.assertIsNone(snap["cpu_busy_pct"])
        self.assertEqual(snap["power_source"], "AC")
        self.assertEqual(snap["thermal_pressure"], "normal")
        self.assertIn("skipped", snap["unavailable_reason"])

    def test_gated_pairs_bracket_each_ordinal_once_instead_of_between_variants(self) -> None:
        quiet = {
            "controlled_load_alive": None,
            "cpu_busy_pct": 1.0,
            "load_1m": 0.1,
            "load_1m_per_cpu": 0.01,
            "load_5m": 0.1,
            "load_15m": 0.1,
            "power_source": "AC",
            "system": "Darwin",
            "thermal_pressure": "normal",
            "unavailable_reason": None,
        }
        events: list[str] = []

        def fake_snapshot(regime, *, measure_cpu=True, query_power_thermal=True):
            events.append(f"snap:{measure_cpu}")
            snap = dict(quiet)
            if not measure_cpu:
                snap["cpu_busy_pct"] = None
            return snap

        def fake_spawn(argv, *, timeout_seconds):
            events.append(f"spawn:{Path(argv[0]).name}")
            return {
                "exit_code": 0,
                "resources": {
                    "major_faults": 0,
                    "minor_faults": 1,
                    "peak_rss_bytes": 1024,
                    "system_cpu_ns": 10,
                    "user_cpu_ns": 20,
                    "voluntary_context_switches": 0,
                    "involuntary_context_switches": 0,
                },
                "stderr": b"",
                "stdout": json.dumps(
                    {
                        "schema": "fdu-perf-probe-v1",
                        "mode": "scan-index",
                        "component_ns": 100,
                        "summary": {"complete": True, "engine_digest": "deadbeef"},
                    }
                ).encode("utf-8"),
                "timed_out": False,
                "wall_ns": 150,
            }

        with tempfile.TemporaryDirectory() as raw:
            root = Path(raw) / "tree"
            scratch = Path(raw) / "scratch"
            _write(root / "a.txt", b"x")
            fp = tree.fingerprint(root, label="fixture")
            fp["engine_digest"] = "deadbeef"
            control_bin = Path(raw) / "control"
            candidate_bin = Path(raw) / "candidate"
            control_bin.write_bytes(b"control")
            candidate_bin.write_bytes(b"candidate")
            variants = [
                measure.Variant(name="control", path=control_bin),
                measure.Variant(name="candidate", path=candidate_bin),
            ]
            import dataclasses

            job = dataclasses.replace(
                measure.PROBE_JOBS["cold-scan-index"],
                verify_oracle=False,
            )
            with (
                mock.patch.object(measure, "_host_pressure_snapshot", side_effect=fake_snapshot),
                mock.patch.object(measure, "_spawn", side_effect=fake_spawn),
                mock.patch.object(tree, "fingerprint", return_value=fp),
            ):
                run_doc = measure.run(
                    root=root,
                    label="fixture",
                    variants=variants,
                    jobs=[job],
                    trials=2,
                    warmups=1,
                    scratch=scratch,
                    host_regime="quiet",
                )

        # Warmups must stay valid even when instantaneous CPU probing is skipped on warmups.
        self.assertTrue(all(s["valid"] for s in run_doc["samples"]))
        # Startup snap:True, then warmup (snap:False around each), then 2 timed pairs:
        # each timed pair runs snap:True -> spawn -> spawn -> snap:True with NO snap between variants.
        gated_spawns = [i for i, e in enumerate(events) if e.startswith("spawn:")][2:]
        self.assertEqual(len(gated_spawns), 4)
        # Pair 0: variants back-to-back with no snapshot between them
        self.assertEqual(gated_spawns[1] - gated_spawns[0], 1)
        # Pair 1: variants back-to-back with no snapshot between them
        self.assertEqual(gated_spawns[3] - gated_spawns[2], 1)


if __name__ == "__main__":
    unittest.main()

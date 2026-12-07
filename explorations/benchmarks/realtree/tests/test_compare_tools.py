from __future__ import annotations

import contextlib
import io
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from benchmarks.realtree import compare_tools


def tool(name: str) -> compare_tools.Tool:
    return compare_tools.Tool(name, compare_tools.CONTRACTS[name], Path("/bin/true"))


def rate_document() -> dict:
    """A two-tool comparison of 2-second medians over 500,000 files and 3 GB."""
    wall = {"median": 2_000_000_000}
    rss = {"median": 8 * 1024 * 1024}
    comparison = {
        "median_change_pct": 50.0,
        "ci95_change_pct": [40.0, 60.0],
    }
    return {
        "anchor": "fdu",
        "baseline_drift": [],
        "competitor_order": ["du"],
        "conditions": {"storage": "internal APFS SSD"},
        "host": {"cpu_model": "Fixture CPU"},
        "invalid_samples": 0,
        "overall": {"fdu": {"metrics": {"wall_ns": wall, "peak_rss_bytes": rss}}},
        "semantic_mismatches": [],
        "statistics": {
            "du": {
                "competitor_vs_fdu": {"wall_ns": comparison},
                "fdu_vs_competitor": {
                    "policy_stability": {"stable": False},
                    "qualification": {
                        "classification": "inconclusive",
                        "confirmable": False,
                        "reasons": [],
                    },
                },
                "tools": {"du": {"metrics": {"wall_ns": wall, "peak_rss_bytes": rss}}},
            }
        },
        "summary_oracle_mismatches": [],
        "tools": {
            "fdu": {"work_class": "indexed-tree"},
            "du": {"work_class": "total-only"},
        },
        "tree": {
            "counts": {"files": 500_000, "total": 600_001},
            "hardlinks": {"duplicate_allocated_bytes": 0, "duplicate_file_entries": 0},
            "sizes": {"allocated_bytes": 3_000_000_000},
        },
        "tree_mutated_during_run": [],
    }


class ToolComparisonTests(unittest.TestCase):
    def test_held_out_release_comparison_rejects_an_uncontrolled_host(self) -> None:
        with self.assertRaisesRegex(compare_tools.ComparisonError, "held-out release evidence"):
            compare_tools.run(
                root=Path("/does/not-matter"),
                label="fixture",
                anchor=tool("fdu-transient-summary"),
                competitors=[tool("dust")],
                trials=3,
                warmups=1,
                baseline_fingerprint=None,
                baseline_output=None,
                storage="fixture",
                campaign_stage="held-out",
                host_regime="uncontrolled",
            )

    def test_held_out_release_comparison_requires_a_traceable_summary_plan(self) -> None:
        with self.assertRaisesRegex(
            compare_tools.ComparisonError, "complete installed-command policy trace"
        ):
            compare_tools.run(
                root=Path("/does/not-matter"),
                label="fixture",
                anchor=tool("fdu"),
                competitors=[tool("dust")],
                trials=3,
                warmups=1,
                baseline_fingerprint=None,
                baseline_output=None,
                storage="fixture",
                campaign_stage="held-out",
                host_regime="quiet",
            )

    def test_warm_cache_evidence_requires_an_explicit_tool_warmup(self) -> None:
        with self.assertRaisesRegex(compare_tools.ComparisonError, "at least one warmup"):
            compare_tools._warm_cache_evidence(0)

        evidence = compare_tools._warm_cache_evidence(3)

        self.assertEqual(evidence["pre_run_full_tree_fingerprints"], 1)
        self.assertEqual(evidence["minimum_full_tree_warmups_per_tool"], 3)
        self.assertEqual(evidence["residency_claim"], "repeated-workload-steady-state")
        note = compare_tools._cache_note({"os_cache": "warm-steady", "os_cache_evidence": evidence})
        self.assertIn("3 full-tree warmups per tool", note)
        self.assertIn("not a claim that every metadata object remained resident", note)

    def test_target_scope_requires_apple_silicon_apfs_and_stable_host_state(self) -> None:
        manifest = {
            "collectors": {"process_rusage": {"supported": True}},
            "filesystem": {"solid_state": True, "type": "apfs"},
            "host": {
                "arch": "arm64",
                "efficiency_cores": 2,
                "performance_cores": 8,
                "power": {"source": "AC"},
                "system": "Darwin",
                "thermal": {"pressure": "normal"},
            },
        }

        self.assertEqual(compare_tools._apple_silicon_apfs_scope_reasons(manifest), [])
        manifest["host"]["power"] = {"source": "battery"}
        manifest["filesystem"]["type"] = "ext4"
        reasons = compare_tools._apple_silicon_apfs_scope_reasons(manifest)
        self.assertIn("AC power is not established", reasons)
        self.assertIn("subject filesystem is not APFS", reasons)

    def test_schedule_keeps_pairs_adjacent_and_alternates_the_anchor(self) -> None:
        competitors = [tool("dust"), tool("gdu"), tool("pdu")]
        schedule = compare_tools._schedule(competitors, trials=4, warmups=1)

        self.assertEqual(len(schedule), 15)
        for ordinal in range(-1, 4):
            at_ordinal = [entry for entry in schedule if entry[1] == ordinal]
            self.assertCountEqual(
                [entry[0].name for entry in at_ordinal],
                ["dust", "gdu", "pdu"],
            )
        for competitor in competitors:
            orders = [
                anchor_first
                for scheduled, _ordinal, _warmup, anchor_first in schedule
                if scheduled == competitor
            ]
            self.assertIn(True, orders)
            self.assertIn(False, orders)

    def test_identity_contains_no_binary_path(self) -> None:
        with tempfile.TemporaryDirectory() as raw:
            binary = Path(raw) / "private-name"
            binary.write_bytes(b"fixture")
            candidate = compare_tools.Tool("bsd-du", compare_tools.CONTRACTS["bsd-du"], binary)

            identity = compare_tools._identity(candidate)

        self.assertNotIn(raw, str(identity))
        self.assertEqual(identity["binary_size_bytes"], 7)
        self.assertEqual(identity["contract"], "bsd-du")
        self.assertEqual(identity["command"], ["{binary}", "-sk", "{root}"])

    def test_aliases_compare_two_binaries_under_the_same_contract(self) -> None:
        binary = str(Path("/usr/bin/true").resolve())
        candidate = compare_tools._parse_tool(f"h62:fdu-transient-summary={binary}")
        control = compare_tools._parse_tool(f"h59:fdu-transient-summary={binary}")

        self.assertEqual(candidate.name, "h62")
        self.assertEqual(control.name, "h59")
        self.assertEqual(candidate.contract, control.contract)
        self.assertEqual(compare_tools._identity(candidate)["contract"], "fdu-transient-summary")

    def test_statistics_compare_each_tool_only_with_its_adjacent_anchor(self) -> None:
        samples = []
        for ordinal in range(3):
            for pair, competitor_wall in (("dust", 200), ("gdu", 50)):
                for name, wall in (("fdu", 100), (pair, competitor_wall)):
                    samples.append(
                        {
                            "pair": pair,
                            "tool": name,
                            "ordinal": ordinal,
                            "warmup": False,
                            "valid": True,
                            "metrics": {
                                "wall_ns": wall,
                                "cpu_ns": wall,
                                "user_cpu_ns": wall,
                                "system_cpu_ns": 0,
                                "peak_rss_bytes": 1,
                                "major_faults": 0,
                                "minor_faults": 0,
                                "input_blocks": 0,
                                "output_blocks": 0,
                                "voluntary_context_switches": 0,
                                "involuntary_context_switches": 0,
                            },
                            "semantic_sha256": None,
                        }
                    )
        document = {
            "anchor": "fdu",
            "competitor_order": ["dust", "gdu"],
            "samples": samples,
        }

        statistics = compare_tools._statistics(document)
        overall = compare_tools._overall(document)

        self.assertEqual(
            statistics["dust"]["competitor_vs_fdu"]["wall_ns"]["median_change_pct"],
            100.0,
        )
        self.assertEqual(
            statistics["gdu"]["competitor_vs_fdu"]["wall_ns"]["median_change_pct"],
            -50.0,
        )
        self.assertEqual(overall["fdu"]["samples"], 6)
        self.assertEqual(overall["dust"]["metrics"]["wall_ns"]["median"], 200)
        self.assertEqual(
            statistics["dust"]["fdu_vs_competitor"]["wall_ns"]["noninferiority"],
            "superior",
        )
        self.assertEqual(
            statistics["dust"]["fdu_vs_competitor"]["qualification"]["classification"],
            "superior",
        )

    def test_release_qualification_needs_held_out_complete_pairs(self) -> None:
        entry = {
            "pairs": 12,
            "ci95_change_pct": [-2.0, 2.0],
            "ci95_delta": [0, 0],
            "noninferiority": "noninferior",
        }
        comparison = {
            "wall_ns": entry,
            **{metric: entry for metric in compare_tools.measure.RESOURCE_REGRESSION_LIMITS_PCT},
            "major_faults": {**entry, "ci95_delta": [-1, 0]},
        }

        held_out = compare_tools._release_qualification(
            comparison,
            campaign_stage="held-out",
            required_pairs=12,
            policy_stability={"stable": True},
        )
        discovery = compare_tools._release_qualification(
            comparison, campaign_stage="discovery", required_pairs=12
        )
        missing_pair = compare_tools._release_qualification(
            comparison,
            campaign_stage="held-out",
            required_pairs=13,
            policy_stability={"stable": True},
        )
        unstable = compare_tools._release_qualification(
            comparison,
            campaign_stage="held-out",
            required_pairs=12,
            policy_stability={"stable": False},
        )

        self.assertTrue(held_out["confirmable"])
        self.assertFalse(discovery["confirmable"])
        self.assertFalse(missing_pair["confirmable"])
        self.assertFalse(unstable["confirmable"])
        self.assertEqual(missing_pair["classification"], "inconclusive")

    def test_installed_policy_stability_fails_on_harm_or_missing_history(self) -> None:
        def sample(
            ordinal: int,
            decisions: list[str],
            *,
            valid: bool = True,
            outcome: str = "held",
        ):
            return {
                "pair": "dust",
                "tool": "fdu",
                "ordinal": ordinal,
                "warmup": False,
                "valid": valid,
                "scan_diagnostics": {
                    "worker_policy": {
                        "outcome": outcome,
                        "windows": [{"decision": decision} for decision in decisions],
                    }
                },
            }

        stable = compare_tools._installed_policy_stability(
            [sample(ordinal, ["hold", "observe_fast"]) for ordinal in range(3)],
            pair="dust",
            anchor="fdu",
            required_samples=3,
        )
        harmful = compare_tools._installed_policy_stability(
            [
                sample(0, ["hold", "observe_fast"]),
                sample(1, ["hold", "observe_slow"], outcome="scaled_up"),
                sample(2, ["hold", "observe_fast"], valid=False),
            ],
            pair="dust",
            anchor="fdu",
            required_samples=3,
        )

        self.assertTrue(stable["stable"])
        self.assertFalse(harmful["stable"])
        self.assertEqual(harmful["harmful_histories"], 1)
        self.assertEqual(harmful["missing_histories"], 1)

    def test_statistics_accept_the_summary_anchor(self) -> None:
        samples = []
        for ordinal in range(3):
            for name, wall in (("fdu-transient-summary", 100), ("dumac", 80)):
                samples.append(
                    {
                        "pair": "dumac",
                        "tool": name,
                        "ordinal": ordinal,
                        "warmup": False,
                        "valid": True,
                        "metrics": {
                            "wall_ns": wall,
                            "cpu_ns": wall,
                            "user_cpu_ns": wall,
                            "system_cpu_ns": 0,
                            "peak_rss_bytes": 1,
                            "major_faults": 0,
                            "minor_faults": 0,
                            "input_blocks": 0,
                            "output_blocks": 0,
                            "voluntary_context_switches": 0,
                            "involuntary_context_switches": 0,
                        },
                        "semantic_sha256": "same",
                    }
                )
        document = {
            "anchor": "fdu-transient-summary",
            "competitor_order": ["dumac"],
            "samples": samples,
        }

        statistics = compare_tools._statistics(document)

        self.assertEqual(
            statistics["dumac"]["competitor_vs_fdu"]["wall_ns"]["median_change_pct"],
            -20.0,
        )

    def test_output_directory_cannot_be_inside_the_subject(self) -> None:
        with tempfile.TemporaryDirectory() as raw:
            root = Path(raw)
            with self.assertRaisesRegex(compare_tools.ComparisonError, "outside --root"):
                compare_tools._require_external_output(root, root / "results")

            with self.assertRaisesRegex(compare_tools.ComparisonError, "outside --root"):
                compare_tools._require_external_file(root, root / "tree.json")

            compare_tools._require_external_output(root, root.parent / "external-results")
            compare_tools._require_external_file(root, root.parent / "external-tree.json")

    def test_observations_dir_and_output_dir_must_be_disjoint(self) -> None:
        with tempfile.TemporaryDirectory() as raw:
            base = Path(raw)
            subject = base / "subject"
            subject.mkdir()
            output_dir = base / "results"
            observations_dir = base / "observations"

            for out, obs in (
                (output_dir, output_dir),
                (output_dir, output_dir / "obs"),
                (output_dir, output_dir / "nested" / "obs"),
                (observations_dir / "results", observations_dir),
                (observations_dir / "nested" / "results", observations_dir),
            ):
                with (
                    self.subTest(output_dir=out, observations_dir=obs),
                    self.assertRaisesRegex(
                        compare_tools.ComparisonError,
                        "--observations-dir and --output-dir must be separate",
                    ),
                ):
                    compare_tools._require_disjoint_directories(out, obs)

            if hasattr(os, "symlink"):
                output_dir.mkdir()
                alias = base / "results-alias"
                alias.symlink_to(output_dir, target_is_directory=True)
                with self.assertRaisesRegex(
                    compare_tools.ComparisonError,
                    "--observations-dir and --output-dir must be separate",
                ):
                    compare_tools._require_disjoint_directories(output_dir, alias / "private")

            compare_tools._require_disjoint_directories(output_dir, observations_dir)
            compare_tools._require_disjoint_directories(output_dir, base / "results-private")

            nested_observations = output_dir / "private"
            stderr = io.StringIO()
            with contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit) as exited:
                compare_tools.main(
                    [
                        "--root",
                        str(subject),
                        "--label",
                        "fixture",
                        "--anchor",
                        f"fdu={sys.executable}",
                        "--tool",
                        f"bsd-du={sys.executable}",
                        "--output-dir",
                        str(output_dir),
                        "--observations-dir",
                        str(nested_observations),
                    ]
                )
            self.assertEqual(exited.exception.code, 2)
            self.assertIn("--observations-dir and --output-dir must be separate", stderr.getvalue())
            self.assertFalse(nested_observations.exists())

            for bad_baseline in (
                observations_dir,
                observations_dir / "baseline.json",
                observations_dir / "nested" / "baseline.json",
            ):
                with (
                    self.subTest(baseline_output=bad_baseline),
                    self.assertRaisesRegex(
                        compare_tools.ComparisonError,
                        "--baseline-output and --observations-dir must not overlap",
                    ),
                ):
                    compare_tools._require_disjoint_baseline_file(bad_baseline, observations_dir)
            compare_tools._require_disjoint_baseline_file(base / "baseline.json", observations_dir)
            stderr = io.StringIO()
            with contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit) as exited:
                compare_tools.main(
                    [
                        "--root",
                        str(subject),
                        "--label",
                        "fixture",
                        "--anchor",
                        f"fdu={sys.executable}",
                        "--tool",
                        f"bsd-du={sys.executable}",
                        "--output-dir",
                        str(output_dir),
                        "--observations-dir",
                        str(observations_dir),
                        "--baseline-output",
                        str(observations_dir / "baseline.json"),
                    ]
                )
            self.assertEqual(exited.exception.code, 2)
            self.assertIn(
                "--baseline-output and --observations-dir must not overlap",
                stderr.getvalue(),
            )
            self.assertFalse(observations_dir.exists())

    def test_render_discloses_hardlink_semantics_without_names(self) -> None:
        note = compare_tools._hardlink_note(
            {
                "hardlinks": {
                    "duplicate_file_entries": 3,
                    "duplicate_allocated_bytes": 8192,
                }
            }
        )

        self.assertIn("3 duplicate", note)
        self.assertIn("8,192", note)
        self.assertIn("not an assertion", note)

    def test_render_reports_absolute_file_and_allocated_byte_rates(self) -> None:
        rendered = compare_tools.render(rate_document())

        self.assertIn(
            "| Median wall-clock time | Wall time vs. fdu | Files/s | GB/s |",
            rendered,
        )
        self.assertIn("| fdu | indexed-tree | 2.0 s | baseline | 250k | 1.5 |", rendered)
        self.assertIn("| du | total-only | 2.0 s | +50% | 250k | 1.5 |", rendered)
        self.assertIn("Rates divide the subject's 500,000 regular files", rendered)
        self.assertIn("3,000,000,000 allocated bytes", rendered)

    def test_compact_rates_preserve_small_measurements(self) -> None:
        wall = {"median": 36_000_000}
        tree = {"counts": {"files": 9}, "sizes": {"allocated_bytes": 4096}}

        self.assertEqual(compare_tools._seconds(wall), "0.036 s")
        self.assertEqual(compare_tools._throughput(tree, wall), ("250", "0.00011"))

    def test_dumac_is_explicitly_total_only(self) -> None:
        contract = compare_tools.CONTRACTS["dumac"]

        self.assertEqual(contract.work_class, "total-only")
        self.assertIn("getattrlistbulk", contract.description)

    def test_dust_adapter_parses_and_verifies_one_exact_total(self) -> None:
        oracle = {
            "counts": {"symlinks": 0},
            "hardlinks": {
                "duplicate_allocated_bytes": 4_096,
                "duplicate_file_entries": 1,
            },
            "sizes": {"allocated_bytes": 12_288},
        }

        observed, error = compare_tools._dust_semantics("8192B ┌── corpus\n".encode(), "", oracle)

        self.assertEqual(observed, 8_192)
        self.assertIsNone(error)

    def test_dust_adapter_counts_directory_blocks_where_the_filesystem_has_them(self) -> None:
        # ext4 gives every directory a block; dust sums it and fdu does not.
        oracle = {
            "counts": {"symlinks": 0},
            "hardlinks": {"duplicate_allocated_bytes": 0},
            "sizes": {"allocated_bytes": 8_192, "directory_allocated_bytes": 8_192},
        }

        observed, error = compare_tools._dust_semantics(b"16384B corpus\n", "", oracle)
        self.assertEqual(observed, 16_384)
        self.assertIsNone(error)

        _observed, error = compare_tools._dust_semantics(b"8192B corpus\n", "", oracle)
        self.assertIn("disagrees with independent oracle", error or "")

    def test_a_censored_peak_rss_renders_as_a_bound(self) -> None:
        censored = [
            {"metrics": {"peak_rss_bytes": None}, "peak_rss_floor_bytes": 50 * 1024 * 1024},
            {"metrics": {"peak_rss_bytes": None}, "peak_rss_floor_bytes": 60 * 1024 * 1024},
        ]
        mixed = [*censored, {"metrics": {"peak_rss_bytes": 70 * 1024 * 1024}}]

        self.assertEqual(compare_tools._censored_peak_rss(censored), 60 * 1024 * 1024)
        self.assertIsNone(compare_tools._censored_peak_rss(mixed))
        self.assertEqual(
            compare_tools._rss_cell(None, {"peak_rss_at_most_bytes": 60 * 1024 * 1024}),
            "≤ 60.0 MiB",
        )
        self.assertEqual(compare_tools._rss_cell(None, {}), "—")
        self.assertEqual(
            compare_tools._rss_cell({"median": 3 * 1024 * 1024}, {}), "3.0 MiB"
        )

    def test_throughput_renders_a_tool_with_no_valid_sample(self) -> None:
        tree = {"counts": {"files": 9}, "sizes": {"allocated_bytes": 4096}}

        self.assertEqual(compare_tools._throughput(tree, None), ("—", "—"))

    def test_dust_adapter_fails_closed_on_every_invalid_output_class(self) -> None:
        oracle = {
            "counts": {"symlinks": 0},
            "hardlinks": {"duplicate_allocated_bytes": 0},
            "sizes": {"allocated_bytes": 8_192},
        }
        cases = (
            (b"8.0K corpus\n", "", "exact byte value"),
            (b"8192B corpus\n4096B child\n", "", "exactly one total row"),
            (b"8192B corpus\n", "permission denied", "warnings or errors"),
            (b"4096B corpus\n", "", "disagrees with independent oracle"),
        )
        for stdout, stderr, message in cases:
            with self.subTest(message=message):
                _observed, error = compare_tools._dust_semantics(stdout, stderr, oracle)
                self.assertIn(message, error or "")

        symlink_oracle = {**oracle, "counts": {"symlinks": 1}}
        _observed, error = compare_tools._dust_semantics(b"8192B corpus\n", "", symlink_oracle)
        self.assertIn("excludes symlink", error or "")

    def test_invalid_tool_sample_exposes_no_claim_metrics(self) -> None:
        result = {
            "exit_code": 0,
            "resources": {field: 1 for field in compare_tools.measure._RESOURCE_FIELDS},
            "stderr": "permission denied",
            "stdout": b"8192B corpus\n",
            "timed_out": False,
            "wall_ns": 10,
        }
        oracle = {
            "counts": {"symlinks": 0},
            "hardlinks": {"duplicate_allocated_bytes": 0},
            "sizes": {"allocated_bytes": 8192},
        }
        regime = compare_tools.measure.HostRegime(name="uncontrolled", initial={})
        with (
            mock.patch.object(compare_tools.measure, "_spawn", return_value=result),
            mock.patch.object(compare_tools.measure, "_host_pressure_snapshot", return_value={}),
        ):
            sample = compare_tools._run_one(
                tool("dust"),
                pair="dust",
                ordinal=0,
                warmup=False,
                root=Path("/fixture"),
                summary_oracle=oracle,
                host_regime=regime,
                timeout_seconds=1,
            )

        self.assertFalse(sample["valid"])
        self.assertTrue(all(value is None for value in sample["metrics"].values()))

    def test_installed_fdu_trace_transport_is_exact_and_separate_from_stderr(self) -> None:
        trace = {"schema": "fdu-scan-diagnostics-v1", "worker_policy": {}}
        transported = (
            compare_tools.FDU_SCAN_DIAGNOSTICS_PREFIX
            + json.dumps(trace, separators=(",", ":"))
            + "\nwarning: fixture\n"
        )

        document, residual, reasons = compare_tools._extract_scan_diagnostics(transported)

        self.assertEqual(document, trace)
        self.assertEqual(residual, "warning: fixture")
        self.assertEqual(reasons, [])

    def test_installed_fdu_trace_transport_fails_closed(self) -> None:
        prefix = compare_tools.FDU_SCAN_DIAGNOSTICS_PREFIX
        cases = (
            ("", "0 policy traces"),
            (prefix + "not-json\n", "was not JSON"),
            (prefix + "[]\n", "not a JSON object"),
            (prefix + "{}\n" + prefix + "{}\n", "2 policy traces"),
        )
        for stderr, message in cases:
            with self.subTest(message=message):
                document, _residual, reasons = compare_tools._extract_scan_diagnostics(stderr)
                self.assertIsNone(document)
                self.assertTrue(any(message in reason for reason in reasons), reasons)

    def test_fdu_index_summary_disables_the_snapshot_but_discloses_the_index(self) -> None:
        contract = compare_tools.CONTRACTS["fdu-index-summary"]

        self.assertEqual(contract.work_class, "indexed-summary")
        self.assertIn("--cache", contract.argv)
        self.assertIn("off", contract.argv)
        self.assertIn("summary", contract.argv)
        self.assertIn("reusable exact metadata index", contract.description)

    def test_fdu_transient_summary_discloses_bounded_retention(self) -> None:
        contract = compare_tools.CONTRACTS["fdu-transient-summary"]

        self.assertEqual(contract.work_class, "transient-summary")
        self.assertIn("--cache", contract.argv)
        self.assertIn("off", contract.argv)
        self.assertIn("--no-gitignore", contract.argv)
        self.assertIn("summary", contract.argv)
        self.assertIn("no path index", contract.description)
        index_summary = compare_tools.CONTRACTS["fdu-index-summary"]
        self.assertNotIn("--no-gitignore", index_summary.argv)

    def test_summary_semantic_digest_ignores_run_specific_envelope_fields(self) -> None:
        first = {
            "schema": "fdu.report/1",
            "generator": "fdu old",
            "root": "/private/one",
            "scan_started_at": "2026-01-01T00:00:00Z",
            "generated_at": "2026-01-01T00:00:01Z",
            "source": "cold_scan",
            "freshness": "fresh",
            "complete": True,
            "errors": [],
            "reports": [{"view": "summary", "summary": {"files": 3}}],
        }
        second = {
            **first,
            "generator": "fdu new",
            "root": "/private/two",
            "scan_started_at": "2027-01-01T00:00:00Z",
            "generated_at": "2027-01-01T00:00:01Z",
        }

        first_digest, first_error = compare_tools._summary_semantic_digest(
            json.dumps(first).encode()
        )
        second_digest, second_error = compare_tools._summary_semantic_digest(
            json.dumps(second).encode()
        )

        self.assertIsNone(first_error)
        self.assertIsNone(second_error)
        self.assertEqual(first_digest, second_digest)

    def test_partial_or_cached_summary_cannot_be_timing_evidence(self) -> None:
        base = {
            "schema": "fdu.report/1",
            "source": "cold_scan",
            "freshness": "fresh",
            "complete": True,
            "errors": [],
            "reports": [{"view": "summary", "summary": {"files": 3}}],
        }
        for change in (
            {"source": "snapshot"},
            {"freshness": "stale"},
            {"complete": False},
            {"errors": [{"message": "unreadable"}]},
        ):
            _digest, error = compare_tools._summary_semantic_digest(
                json.dumps({**base, **change}).encode()
            )
            self.assertIsNotNone(error)

    def test_current_report_layout_is_read_from_provenance_and_status(self) -> None:
        """`fdu.report/7` nests the run facts; a flat reader rejected every sample."""
        base = {
            "schema": "fdu.report/7",
            "root": "/private/one",
            "status": {"complete": True, "coverage": {"kind": "complete"}, "errors": []},
            "provenance": {
                "source": "cold_scan",
                "freshness": "fresh",
                "generated_at": "2026-01-01T00:00:01Z",
            },
            "reports": [{"view": "summary", "summary": {"files": 3}}],
        }
        later = {
            **base,
            "root": "/private/two",
            "provenance": {**base["provenance"], "generated_at": "2027-01-01T00:00:01Z"},
        }

        first, first_error = compare_tools._summary_semantic_digest(json.dumps(base).encode())
        second, second_error = compare_tools._summary_semantic_digest(json.dumps(later).encode())
        self.assertIsNone(first_error)
        self.assertIsNone(second_error)
        self.assertEqual(first, second)

        for key, change in (
            ("provenance", {"source": "snapshot", "freshness": "fresh"}),
            ("provenance", {"source": "cold_scan", "freshness": "stale"}),
            ("status", {"complete": False, "errors": []}),
            ("status", {"complete": True, "errors": [{"message": "unreadable"}]}),
        ):
            with self.subTest(key=key, change=change):
                _digest, error = compare_tools._summary_semantic_digest(
                    json.dumps({**base, key: change}).encode()
                )
                self.assertIsNotNone(error)

    def test_summary_oracle_checks_counts_and_both_byte_totals(self) -> None:
        oracle = {
            "counts": {"directories": 5, "files": 9},
            "sizes": {"apparent_bytes": 1234, "allocated_bytes": 4096},
            "newest_file_mtime_ns": 17,
        }
        summary = {
            "files": 9,
            "dirs": 4,
            "bytes": 1234,
            "allocated": 4096,
            "newest_mtime_ns": 17,
        }

        self.assertIsNone(compare_tools._summary_oracle_error(summary, oracle))

        summary["allocated"] = 8192
        error = compare_tools._summary_oracle_error(summary, oracle)

        self.assertIsNotNone(error)
        self.assertIn("allocated=8192", error or "")
        self.assertIn("oracle 4096", error or "")

    def test_summary_oracle_excludes_the_subject_root_from_directory_count(self) -> None:
        oracle = {
            "counts": {"directories": 1, "files": 0},
            "sizes": {"apparent_bytes": 0, "allocated_bytes": 0},
            "newest_file_mtime_ns": None,
        }
        summary = {
            "files": 0,
            "dirs": 0,
            "bytes": 0,
            "allocated": 0,
            "newest_mtime_ns": None,
        }

        self.assertIsNone(compare_tools._summary_oracle_error(summary, oracle))

    def _one_clock_oracle(self) -> dict:
        """A fingerprint whose newest file was modified at 17 and last changed at 40."""
        return {
            "counts": {"directories": 5, "files": 9},
            "sizes": {"apparent_bytes": 1234, "allocated_bytes": 4096},
            "newest_file_mtime_ns": 17,
            "newest_file_changed_ns": 40,
        }

    def _one_clock_summary(self, newest: int) -> dict:
        """A summary that names its newest file time by the report's one clock."""
        return {
            "files": 9,
            "dirs": 4,
            "bytes": 1234,
            "allocated": 4096,
            "newest_file_time_ns": newest,
        }

    def test_a_change_clock_summary_is_held_to_the_newest_change_time(self) -> None:
        """The change clock reads change time, so mtime is the wrong answer there."""
        oracle = self._one_clock_oracle()

        self.assertIsNone(
            compare_tools._summary_oracle_error(self._one_clock_summary(40), oracle, "changed")
        )
        error = compare_tools._summary_oracle_error(self._one_clock_summary(17), oracle, "changed")
        self.assertEqual(
            error,
            "summary newest_file_time_ns=17 disagrees with independent oracle 40",
        )

    def test_a_summary_that_names_its_time_without_a_clock_is_malformed(self) -> None:
        """Every report that prints the field echoes its clock, so none is assumed."""
        oracle = self._one_clock_oracle()

        for newest in (17, 40):
            with self.subTest(newest=newest):
                self.assertEqual(
                    compare_tools._summary_oracle_error(
                        self._one_clock_summary(newest), oracle, None
                    ),
                    "summary names newest_file_time_ns, but its request echo names no clock",
                )

    def test_a_modification_clock_summary_is_held_to_the_newest_mtime(self) -> None:
        oracle = self._one_clock_oracle()

        self.assertIsNone(
            compare_tools._summary_oracle_error(self._one_clock_summary(17), oracle, "modified")
        )
        error = compare_tools._summary_oracle_error(self._one_clock_summary(40), oracle, "modified")
        self.assertEqual(
            error, "summary newest_file_time_ns=40 disagrees with independent oracle 17"
        )

    def test_a_fingerprint_without_the_change_clock_skips_only_that_time(self) -> None:
        """A baseline recorded before the field existed cannot fail a change-clock run."""
        oracle = self._one_clock_oracle()
        del oracle["newest_file_changed_ns"]

        self.assertIsNone(
            compare_tools._summary_oracle_error(self._one_clock_summary(99), oracle, "changed")
        )
        # The modification clock is still checkable, and so is every tally.
        self.assertIsNotNone(
            compare_tools._summary_oracle_error(self._one_clock_summary(99), oracle, "modified")
        )
        wrong_files = {**self._one_clock_summary(99), "files": 8}
        self.assertIn(
            "files=8",
            compare_tools._summary_oracle_error(wrong_files, oracle, "changed") or "",
        )

    def test_a_one_clock_binary_summary_is_held_to_mtime_whatever_the_clock(self) -> None:
        """A control binary from before the change clock prints `newest_mtime_ns`."""
        oracle = self._one_clock_oracle()
        summary = {**self._one_clock_summary(0), "newest_mtime_ns": 17}
        del summary["newest_file_time_ns"]

        self.assertIsNone(compare_tools._summary_oracle_error(summary, oracle, None))
        summary["newest_mtime_ns"] = 40
        self.assertEqual(
            compare_tools._summary_oracle_error(summary, oracle, None),
            "summary newest_mtime_ns=40 disagrees with independent oracle 17",
        )

    def test_a_summary_on_an_unknown_clock_is_not_accepted(self) -> None:
        error = compare_tools._summary_oracle_error(
            self._one_clock_summary(40), self._one_clock_oracle(), "accessed"
        )

        self.assertIsNotNone(error)
        self.assertIn("'accessed'", error or "")

    def test_the_clock_is_read_from_the_request_echo_and_kept_out_of_the_digest(self) -> None:
        base = {
            "schema": "fdu.report/12",
            "status": {"complete": True, "errors": []},
            "provenance": {"source": "cold_scan", "freshness": "fresh"},
            "reports": [{"view": "summary", "summary": {"files": 3}}],
        }
        echoed = {**base, "request": {"time": "modified"}}

        digest, summary, clock, error = compare_tools._summary_semantics(
            json.dumps(echoed).encode()
        )
        self.assertIsNone(error)
        self.assertEqual(clock, "modified")
        self.assertEqual(summary, {"files": 3})
        bare_digest, _summary, bare_clock, _error = compare_tools._summary_semantics(
            json.dumps(base).encode()
        )
        self.assertIsNone(bare_clock)
        self.assertEqual(digest, bare_digest)

    def test_summary_semantic_mismatch_invalidates_both_sides_of_the_pair(self) -> None:
        samples = [
            {
                "pair": "fdu-index-summary",
                "tool": "fdu-transient-summary",
                "ordinal": 2,
                "warmup": False,
                "valid": True,
                "reasons": [],
                "semantic_sha256": "compact",
            },
            {
                "pair": "fdu-index-summary",
                "tool": "fdu-index-summary",
                "ordinal": 2,
                "warmup": False,
                "valid": True,
                "reasons": [],
                "semantic_sha256": "indexed",
            },
        ]

        mismatches = compare_tools._invalidate_semantic_mismatches(
            samples, anchor="fdu-transient-summary"
        )

        self.assertEqual(len(mismatches), 1)
        self.assertFalse(samples[0]["valid"])
        self.assertFalse(samples[1]["valid"])
        self.assertIn("semantics differ", samples[0]["reasons"][0])

    def test_matching_summary_semantics_remain_valid(self) -> None:
        samples = [
            {
                "pair": "fdu-index-summary",
                "tool": name,
                "ordinal": 0,
                "warmup": False,
                "valid": True,
                "reasons": [],
                "semantic_sha256": "same",
            }
            for name in ("fdu-transient-summary", "fdu-index-summary")
        ]

        mismatches = compare_tools._invalidate_semantic_mismatches(
            samples, anchor="fdu-transient-summary"
        )

        self.assertEqual(mismatches, [])
        self.assertTrue(all(sample["valid"] for sample in samples))


class DefaultTreeContractTests(unittest.TestCase):
    """The contract for what users actually type, and its one dangerous requirement.

    Every other fdu contract passes `--cache off`, so the harness never had to care
    where a tool keeps state. This one measures the default invocation, which may write a
    snapshot (every binary before `--cache auto` stopped writing one did), and measuring
    that against the operator's real cache directory would let an unrelated earlier run
    decide this run's starting state.
    """

    def test_the_contract_is_the_bare_default_invocation(self) -> None:
        contract = compare_tools.CONTRACTS["fdu-default-tree"]

        self.assertEqual(contract.work_class, "default-tree")
        # No --cache, no --view, no --depth: the point is that a user typed none of them.
        self.assertNotIn("--cache", contract.argv)
        self.assertNotIn("--view", contract.argv)
        self.assertNotIn("--depth", contract.argv)
        self.assertEqual(contract.argv, ("{binary}", "--color", "never", "{root}"))
        self.assertIn("writes it inside the timed run", contract.description)

    def test_only_default_cache_contracts_declare_a_cache_write(self) -> None:
        # The two contracts that leave the cache policy at its default; every other fdu
        # contract passes `--cache off`.
        writers = {
            name for name, contract in compare_tools.CONTRACTS.items() if contract.writes_cache
        }
        self.assertEqual(writers, {"fdu-default-tree", "fdu-code-cached-no-ignore"})
        for name in writers:
            self.assertFalse(
                any(item.startswith("--cache") for item in compare_tools.CONTRACTS[name].argv)
            )

    def test_a_cache_writing_run_without_an_isolated_directory_fails_closed(self) -> None:
        # The failure that matters: silently falling back to $HOME/Library/Caches would
        # measure against whatever the operator happened to have there, and leave a
        # snapshot of the subject tree behind. Refuse instead.
        tool = compare_tools.Tool(
            name="fdu",
            contract=compare_tools.CONTRACTS["fdu-default-tree"],
            binary=Path("/usr/bin/true"),
        )
        with self.assertRaises(compare_tools.ComparisonError) as raised:
            compare_tools._run_one(
                tool,
                pair="dust",
                ordinal=0,
                warmup=False,
                root=Path("/tmp"),
                summary_oracle={},
                host_regime=None,
                timeout_seconds=1.0,
                cache_home=None,
            )
        self.assertIn("no isolated cache directory", str(raised.exception))

    def test_the_default_contract_may_anchor_a_comparison(self) -> None:
        # It measures fdu, so it is a legal anchor; it is not a summary contract, so the
        # held-out release gate still refuses it. Both halves matter.
        self.assertNotIn("fdu-default-tree", compare_tools.FDU_SUMMARY_CONTRACTS)


FDU_CODE_TABLE = """\
Code lines   Share   Comments      Blank  Analyzed files  Language
26,059,137   99.0%  4,229,132  4,286,449   59,786/59,786  C           (26,059,137 unknown)
         —       —          —          —         0/1,338  Assembly
26,312,547  100.0%  4,290,517  4,343,072   61,452/65,896  TOTAL       (26,312,547 unknown)
""".encode()

SCC_TABLE = """\
───────────────────────────────────────────────────────────────────────────────
Language                    Files       Lines     Blanks    Comments       Code
───────────────────────────────────────────────────────────────────────────────
C                          34,661  24,595,873  3,545,815   2,752,964 18,297,094
───────────────────────────────────────────────────────────────────────────────
Total                      81,820  39,097,537  4,906,599   4,465,118 29,725,820
───────────────────────────────────────────────────────────────────────────────
""".encode()

TOKEI_TABLE = b"""\
 Language              Files        Lines         Code     Comments       Blanks
 C                     34661     24595873     18301279      2751125      3543469
 Rust                     76        12370         8982         1819         1569
 |- Markdown              70         6425          772         4247         1406
 (Total)                            18795         9754         6066         2975
 Total                 81894     39095423     29615689      4577792      4901942
"""


class LineCountContractTests(unittest.TestCase):
    """Source-line counters: two arms, three tools, and no cross-tool semantic check."""

    def test_each_arm_runs_the_protocol_commands(self) -> None:
        expected = {
            "fdu-code-no-ignore": (
                "{binary}",
                "--analyze=code",
                "--view=code",
                "--no-gitignore",
                "--cache=off",
                "--color=never",
                "--quiet",
                "{root}",
            ),
            "fdu-code-gitignore": (
                "{binary}",
                "--analyze=code",
                "--view=code",
                "--ignored=exclude",
                "--exclude=.git/**",
                "--cache=off",
                "--color=never",
                "--quiet",
                "{root}",
            ),
            "scc-no-ignore": (
                "{binary}",
                "--no-gitignore",
                "--no-ignore",
                "--no-scc-ignore",
                "--no-gitmodule",
                "-c",
                "--no-cocomo",
                "--no-size",
                "{root}",
            ),
            "scc-gitignore": ("{binary}", "-c", "--no-cocomo", "--no-size", "{root}"),
            "tokei-no-ignore": ("{binary}", "--no-ignore", "--hidden", "{root}"),
            "tokei-gitignore": ("{binary}", "--hidden", "--exclude", ".git", "{root}"),
        }
        for name, argv in expected.items():
            with self.subTest(contract=name):
                contract = compare_tools.CONTRACTS[name]
                self.assertEqual(contract.argv, argv)
                self.assertEqual(contract.work_class, "code-by-language")
                self.assertIsNotNone(contract.code_table)
                # Text, never JSON: tokei's JSON carries every file's record.
                self.assertFalse({"-o", "-f", "--format=json"} & set(argv))
                arm = "no-ignore" if name.endswith("-no-ignore") else "gitignore"
                self.assertEqual(contract.measures, f"source-lines-{arm}")

    def test_the_cached_count_repeats_the_ignore_off_command_with_its_cache(self) -> None:
        cached = compare_tools.CONTRACTS["fdu-code-cached-no-ignore"]
        uncached = compare_tools.CONTRACTS["fdu-code-no-ignore"]

        self.assertEqual(
            cached.argv, tuple(item for item in uncached.argv if item != "--cache=off")
        )
        self.assertTrue(cached.writes_cache)
        self.assertEqual(cached.measures, uncached.measures)
        self.assertEqual(cached.code_table, "fdu")
        self.assertEqual(cached.work_class, "code-by-language-cached")

    def test_a_contract_names_a_table_layout_exactly_when_it_counts_lines(self) -> None:
        # A line-count contract without a layout would still pair, but its samples would
        # never be checked for a total row or for stable totals.
        for name, contract in compare_tools.CONTRACTS.items():
            with self.subTest(contract=name):
                self.assertEqual(contract.code_table is None, contract.measures == "disk-usage")

    def test_only_the_fdu_arms_may_anchor(self) -> None:
        self.assertEqual(
            compare_tools.FDU_CODE_CONTRACTS,
            {"fdu-code-no-ignore", "fdu-code-cached-no-ignore", "fdu-code-gitignore"},
        )
        self.assertTrue(compare_tools.FDU_CODE_CONTRACTS <= compare_tools.FDU_ANCHOR_CONTRACTS)
        self.assertFalse(compare_tools.FDU_CODE_CONTRACTS & compare_tools.FDU_SUMMARY_CONTRACTS)
        self.assertNotIn("scc-no-ignore", compare_tools.FDU_ANCHOR_CONTRACTS)

    def test_a_comparison_admits_one_measure_and_one_arm(self) -> None:
        cases = (
            ("fdu-code-no-ignore", "dust"),
            ("fdu-code-no-ignore", "scc-gitignore"),
            ("fdu-code-gitignore", "tokei-no-ignore"),
            ("fdu-default-tree", "scc-no-ignore"),
        )
        for anchor, competitor in cases:
            with (
                self.subTest(anchor=anchor, competitor=competitor),
                self.assertRaisesRegex(compare_tools.ComparisonError, "measure the same"),
            ):
                compare_tools.run(
                    root=Path("/does/not-matter"),
                    label="fixture",
                    anchor=tool(anchor),
                    competitors=[tool(competitor)],
                    trials=3,
                    warmups=1,
                    baseline_fingerprint=None,
                    baseline_output=None,
                    storage="fixture",
                )

    def test_each_layout_parses_its_total_row(self) -> None:
        cases = (
            ("fdu", FDU_CODE_TABLE, (61_452, 26_312_547, 4_290_517, 4_343_072)),
            ("scc", SCC_TABLE, (81_820, 29_725_820, 4_465_118, 4_906_599)),
            # The grand total, not a language's `(Total)` with its embedded children.
            ("tokei", TOKEI_TABLE, (81_894, 29_615_689, 4_577_792, 4_901_942)),
        )
        for layout, stdout, (files, code, comment, blank) in cases:
            with self.subTest(layout=layout):
                totals, error = compare_tools._code_table_totals(layout, stdout, "")
                self.assertIsNone(error)
                self.assertEqual(
                    totals, {"files": files, "code": code, "comment": comment, "blank": blank}
                )

    def test_fdus_own_performance_line_is_not_a_warning(self) -> None:
        # A build run as it ships, without --quiet, prints its performance line on stderr
        # after every report; anything else there still invalidates the count.
        for line in (
            "perf: took 8.56 s to walk 86,630 files; analysis 86,630 fresh, 0 cached; cold scan",
            "Performance: walked 86,630 files / 1.6 GiB; cold scan; total 8.21 s",
        ):
            totals, error = compare_tools._code_table_totals("fdu", FDU_CODE_TABLE, line + "\n")
            self.assertIsNone(error, line)
            self.assertEqual(totals["files"], 61_452)
        _totals, error = compare_tools._code_table_totals(
            "fdu", FDU_CODE_TABLE, "perf: took 1 s\nwarn: could not read a file\n"
        )
        self.assertIn("warnings or errors", error or "")
        _totals, error = compare_tools._code_table_totals("scc", SCC_TABLE, "perf: took 1 s\n")
        self.assertIn("warnings or errors", error or "")

    def test_the_total_row_parser_fails_closed(self) -> None:
        unmeasured = FDU_CODE_TABLE.replace(b"26,312,547  100.0%", "—  —".encode())
        cases = (
            ("scc", SCC_TABLE, "error reading file", "warnings or errors"),
            ("scc", b"Language Files\n", "", "exactly one total row"),
            ("tokei", TOKEI_TABLE + TOKEI_TABLE, "", "exactly one total row"),
            ("fdu", unmeasured, "", "exactly one total row"),
            ("fdu", b"\xff\xfe", "", "not UTF-8"),
        )
        for layout, stdout, stderr, message in cases:
            with self.subTest(layout=layout, message=message):
                totals, error = compare_tools._code_table_totals(layout, stdout, stderr)
                self.assertIsNone(totals)
                self.assertIn(message, error or "")

    def test_a_sample_records_its_totals(self) -> None:
        result = {
            "exit_code": 0,
            "resources": {field: 1 for field in compare_tools.measure._RESOURCE_FIELDS},
            "stderr": "",
            "stdout": SCC_TABLE,
            "timed_out": False,
            "wall_ns": 10,
        }
        regime = compare_tools.measure.HostRegime(name="uncontrolled", initial={})
        with (
            mock.patch.object(compare_tools.measure, "_spawn", return_value=result),
            mock.patch.object(compare_tools.measure, "_host_pressure_snapshot", return_value={}),
        ):
            sample = compare_tools._run_one(
                tool("scc-no-ignore"),
                pair="scc-no-ignore",
                ordinal=0,
                warmup=False,
                root=Path("/fixture"),
                summary_oracle={},
                host_regime=regime,
                timeout_seconds=1,
            )

        self.assertTrue(sample["valid"], sample["reasons"])
        self.assertEqual(sample["code_totals"]["code"], 29_725_820)
        # Line totals never enter the byte-report digest that pairs are checked against.
        self.assertIsNone(sample["semantic_sha256"])

    def test_a_tool_with_two_answers_on_one_tree_loses_every_sample(self) -> None:
        def sample(name: str, code: int) -> dict:
            totals = {"files": 1, "code": code, "comment": 0, "blank": 0}
            return {"tool": name, "valid": True, "reasons": [], "code_totals": totals}

        samples = [sample("fdu", 5), sample("fdu", 5), sample("tokei", 4), sample("tokei", 6)]

        mismatches = compare_tools._invalidate_unstable_code_totals(samples)

        self.assertEqual([entry["tool"] for entry in mismatches], ["tokei"])
        self.assertTrue(all(entry["valid"] for entry in samples[:2]))
        self.assertFalse(any(entry["valid"] for entry in samples[2:]))
        self.assertIn("2 different line totals", samples[2]["reasons"][0])

    def test_the_report_lists_each_tools_totals(self) -> None:
        document = {
            "anchor": "fdu",
            "competitor_order": ["scc", "tokei"],
            "code_totals": {
                "fdu": {"files": 2, "code": 1_000, "comment": 3, "blank": 4},
                "scc": {"files": 5, "code": 2_000, "comment": 6, "blank": 7},
                "tokei": None,
            },
            "code_total_mismatches": [],
        }

        section = "\n".join(compare_tools._code_totals_section(document))

        self.assertIn("| fdu | 2 | 1,000 | 3 | 4 |", section)
        self.assertIn("| tokei | — | — | — | — |", section)
        self.assertIn("differ by design", section)
        self.assertEqual(compare_tools._code_totals_section({"anchor": "fdu"}), [])

    def test_each_tool_records_the_totals_it_reported(self) -> None:
        totals = {"files": 1, "code": 5, "comment": 0, "blank": 0}
        samples = [
            # An invalid first sample leaves no totals; a later valid one supplies them.
            {"tool": "fdu", "code_totals": None},
            {"tool": "fdu", "code_totals": totals},
            {"tool": "fdu", "code_totals": dict(totals)},
            {"tool": "scc"},
        ]

        self.assertEqual(compare_tools._code_totals_by_tool(samples), {"fdu": totals, "scc": None})

    def test_a_line_count_report_shows_no_metadata_rates(self) -> None:
        # The tree's allocated bytes per second would describe no work a counter did.
        document = {**rate_document(), "code_totals": {"fdu": None, "du": None}}

        rendered = compare_tools.render(document)

        self.assertIn("| fdu | indexed-tree | 2.0 s | baseline | — | — |", rendered)
        self.assertIn("| du | total-only | 2.0 s | +50% | — | — |", rendered)
        self.assertIn("not shown for line counters", rendered)
        self.assertNotIn("Rates divide", rendered)


def cache_contract(
    name: str,
    *,
    scope: str = "comparison",
    setup: tuple = (),
    anchor: bool = True,
    argv: tuple = ("{binary}", "timed", "{root}"),
    stdout_metrics=None,
    primary_metric: str = "wall_ns",
) -> compare_tools.ToolContract:
    return compare_tools.ToolContract(
        name=name,
        work_class="fixture",
        description="fixture",
        argv=argv,
        version_argv=(),
        writes_cache=True,
        measures="fixture",
        cache_scope=scope,
        setup_argv=setup,
        fdu_anchor=anchor,
        stdout_metrics=stdout_metrics,
        primary_metric=primary_metric,
    )


def read_component(stdout: bytes, fingerprint: dict) -> tuple:
    """A probe-like output reader: the timer from the output, no complaints."""
    return {"component_ns": json.loads(stdout)["component_ns"]}, []


class CacheScopeTests(unittest.TestCase):
    """Per-tool and per-sample cache directories, and the untimed setup step.

    The fake spawn records what each process found in its cache directory and then
    writes a file there, as a cache-writing build would, so each test can see exactly
    which state every process started from.
    """

    def run_cell(
        self,
        anchor: compare_tools.ToolContract,
        competitor: compare_tools.ToolContract,
        *,
        fail_setup: bool = False,
        observation_sink=None,
    ) -> tuple:
        calls: list = []

        def spawn(argv, *, timeout_seconds, environment_overrides=None, include_raw=False):
            home = (environment_overrides or {}).get("XDG_CACHE_HOME")
            found = sorted(path.name for path in Path(home).iterdir()) if home else None
            previous = calls[-1]["home"] if calls else None
            calls.append(
                {
                    "argv": list(argv),
                    "home": home,
                    "found": found,
                    # Whether the previous process's directory, if it was another, survives.
                    "previous_kept": previous != home and Path(previous).exists()
                    if previous
                    else False,
                }
            )
            if home:
                (Path(home) / f"written-{len(calls)}").write_text("x")
            setup = argv[1] == "setup"
            result = {
                "exit_code": 1 if setup and fail_setup else 0,
                "timed_out": False,
                "wall_ns": 1_000_000 + len(calls),
                "stdout": json.dumps({"component_ns": 1_000 + len(calls)}).encode(),
                "stderr": "",
                "resources": {field: 1 for field in compare_tools.measure._RESOURCE_FIELDS},
            }
            if include_raw:
                result["raw_observation"] = {"stderr": b"", "environment": environment_overrides}
            return result

        fingerprint = {
            "schema": "fixture",
            "root_id": "r",
            "engine_digest": "d",
            "counts": {"files": 1, "directories": 1, "total": 2},
            "sizes": {"allocated_bytes": 1, "apparent_bytes": 1},
        }
        with tempfile.TemporaryDirectory() as scratch:
            binary = Path(scratch) / "fdu"
            binary.write_bytes(b"fixture")
            root = Path(scratch) / "tree"
            root.mkdir()
            with (
                mock.patch.object(compare_tools.tree, "fingerprint", return_value=fingerprint),
                mock.patch.object(compare_tools.measure, "_spawn", side_effect=spawn),
                mock.patch.object(
                    compare_tools.measure, "_host_pressure_snapshot", return_value={}
                ),
                mock.patch.object(compare_tools.measure, "host_facts", return_value={}),
                mock.patch.object(compare_tools, "_progress"),
            ):
                document = compare_tools.run(
                    root=root,
                    label="fixture",
                    anchor=compare_tools.Tool("anchor", anchor, binary),
                    competitors=[compare_tools.Tool("other", competitor, binary)],
                    trials=3,
                    warmups=1,
                    baseline_fingerprint=None,
                    baseline_output=None,
                    storage="fixture",
                    observation_sink=observation_sink,
                )
        return document, calls

    def test_sink_covers_both_arms_warmups_and_setups_without_changing_the_document(self) -> None:
        contract = cache_contract("a", scope="sample", setup=("{binary}", "setup", "{root}"))
        retained = []
        with mock.patch.object(compare_tools.time, "time", return_value=0):
            plain, _ = self.run_cell(contract, contract)
            observed, _ = self.run_cell(
                contract,
                contract,
                observation_sink=lambda context, raw: retained.append((context, raw)),
            )
        self.assertEqual(json.dumps(observed, sort_keys=True), json.dumps(plain, sort_keys=True))
        expected = [
            (sample["pair"], sample["tool"], sample["ordinal"], sample["warmup"], phase)
            for sample in observed["samples"]
            for phase in ("setup", "timed")
        ]
        actual = [
            (
                context["pair"],
                context["tool"],
                context["ordinal"],
                context["warmup"],
                context["phase"],
            )
            for context, raw in retained
        ]
        self.assertEqual(actual, expected)
        self.assertEqual(len(actual), len(set(actual)))
        self.assertEqual(len(actual), 16)  # One warm-up + three pairs, both arms and phases.
        self.assertTrue(all("raw_observation" in raw for context, raw in retained))

    def test_the_default_scope_shares_one_directory_as_before(self) -> None:
        document, calls = self.run_cell(cache_contract("a"), cache_contract("b"))

        self.assertEqual(len({call["home"] for call in calls}), 1)
        # Later processes see what earlier ones wrote: one shared, persistent directory.
        self.assertEqual(calls[0]["found"], [])
        self.assertEqual(len(calls[-1]["found"]), len(calls) - 1)
        # A run whose contracts declare nothing new keeps the artifact's old shape.
        self.assertNotIn("cache_scope", document["tools"]["anchor"])
        self.assertNotIn("setup_command", document["tools"]["anchor"])
        self.assertNotIn("setup", document["samples"][0])

    def test_a_tool_scope_keeps_each_builds_own_directory_for_the_whole_run(self) -> None:
        document, calls = self.run_cell(
            cache_contract("a", scope="tool"), cache_contract("b", scope="tool")
        )

        homes = {call["home"] for call in calls}
        self.assertEqual(len(homes), 2)
        for home in homes:
            mine = [call for call in calls if call["home"] == home]
            # Each process finds exactly what the same tool's earlier processes wrote.
            self.assertEqual([len(call["found"]) for call in mine], list(range(len(mine))))
        self.assertEqual(document["tools"]["anchor"]["cache_scope"], "tool")

    def test_a_sample_scope_starts_every_process_from_an_empty_directory(self) -> None:
        document, calls = self.run_cell(
            cache_contract("a", scope="sample"), cache_contract("b", scope="sample")
        )

        self.assertEqual(len({call["home"] for call in calls}), len(calls))
        self.assertTrue(all(call["found"] == [] for call in calls))
        # Each sample's directory is gone before the next process starts.
        self.assertFalse(any(call["previous_kept"] for call in calls))
        self.assertEqual(document["invalid_samples"], 0)

    def test_a_setup_fills_the_same_fresh_directory_just_before_the_timed_run(self) -> None:
        setup = ("{binary}", "setup", "{root}")
        document, calls = self.run_cell(
            cache_contract("a", scope="sample", setup=setup),
            cache_contract("b", scope="sample", setup=setup),
        )

        self.assertEqual(len(calls), 2 * len(document["samples"]))
        for setup_call, timed_call in zip(calls[::2], calls[1::2]):
            self.assertEqual(setup_call["argv"][1], "setup")
            self.assertEqual(timed_call["argv"][1], "timed")
            self.assertEqual(setup_call["home"], timed_call["home"])
            self.assertEqual(setup_call["found"], [])
            # The timed process finds only what its own setup wrote.
            self.assertEqual(len(timed_call["found"]), 1)
        sample = document["samples"][0]
        self.assertEqual(sample["setup"]["exit_code"], 0)
        # The timed figure is the timed process's own, not the setup's.
        self.assertEqual(sample["metrics"]["wall_ns"], 1_000_000 + 2)
        self.assertEqual(document["tools"]["anchor"]["setup_command"], list(setup))
        self.assertEqual(document["tools"]["anchor"]["cache_scope"], "sample")

    def test_a_failed_setup_invalidates_its_sample(self) -> None:
        setup = ("{binary}", "setup", "{root}")
        document, _ = self.run_cell(
            cache_contract("a", scope="sample", setup=setup),
            cache_contract("b", scope="sample", setup=setup),
            fail_setup=True,
        )

        self.assertGreater(document["invalid_samples"], 0)
        self.assertIn("untimed setup command exited with 1", document["samples"][0]["reasons"])

    def test_an_unknown_scope_or_a_non_fdu_anchor_is_refused(self) -> None:
        with self.assertRaisesRegex(compare_tools.ComparisonError, "unknown cache scope"):
            self.run_cell(cache_contract("a", scope="forever"), cache_contract("b"))
        with self.assertRaisesRegex(compare_tools.ComparisonError, "must use an fdu contract"):
            self.run_cell(cache_contract("a", anchor=False), cache_contract("b"))

    def test_a_cache_placeholder_names_each_samples_own_directory(self) -> None:
        snapshot = "{cache}/snapshot.fdu"
        contract = cache_contract(
            "a",
            scope="sample",
            argv=("{binary}", "timed", snapshot),
            setup=("{binary}", "setup", snapshot),
        )
        _document, calls = self.run_cell(contract, contract)

        for setup_call, timed_call in zip(calls[::2], calls[1::2]):
            self.assertEqual(setup_call["argv"][2], f"{setup_call['home']}/snapshot.fdu")
            self.assertEqual(timed_call["argv"][2], setup_call["argv"][2])
        with self.assertRaisesRegex(compare_tools.ComparisonError, "names the cache directory"):
            compare_tools._expand(("{cache}/x",), Path("fdu"), Path("tree"))

    def test_output_metrics_are_recorded_compared_and_summarized(self) -> None:
        contract = cache_contract(
            "a", stdout_metrics=read_component, primary_metric="component_ns"
        )
        document, _calls = self.run_cell(contract, contract)

        sample = next(s for s in document["samples"] if not s["warmup"])
        self.assertIsNotNone(sample["metrics"]["component_ns"])
        self.assertIn("component_ns", document["overall"]["anchor"]["metrics"])
        self.assertEqual(
            document["statistics"]["other"]["competitor_vs_fdu"]["component_ns"]["pairs"], 3
        )
        self.assertEqual(document["tools"]["anchor"]["primary_metric"], "component_ns")

    def test_output_reasons_invalidate_and_a_plain_run_keeps_its_shape(self) -> None:
        refusing = cache_contract(
            "a", stdout_metrics=lambda out, fingerprint: ({"component_ns": 5}, ["oracle disagrees"])
        )
        document, _ = self.run_cell(refusing, refusing)
        self.assertEqual(document["invalid_samples"], 6)
        self.assertIsNone(document["samples"][0]["metrics"]["component_ns"])

        plain, _ = self.run_cell(cache_contract("a"), cache_contract("b"))
        self.assertNotIn("component_ns", plain["overall"]["anchor"]["metrics"])
        self.assertNotIn("primary_metric", plain["tools"]["anchor"])

    def test_a_timed_metric_needs_a_reader_and_one_metric_per_run(self) -> None:
        with self.assertRaisesRegex(compare_tools.ComparisonError, "reads no output"):
            self.run_cell(cache_contract("a", primary_metric="component_ns"), cache_contract("b"))
        component = cache_contract("a", stdout_metrics=read_component, primary_metric="component_ns")
        with self.assertRaisesRegex(compare_tools.ComparisonError, "the same metric"):
            self.run_cell(component, cache_contract("b"))


class RawSpawnObservationTests(unittest.TestCase):
    """Fixed wait4, output and clock values; no child or timing measurement is run."""

    def spawn(self, *, include_raw=False, platform="linux", wait_error=None, supported=True):
        measure = compare_tools.measure
        usage = SimpleNamespace(
            ru_utime=0.1234567891,
            ru_stime=0.0000000004,
            ru_maxrss=42,
            ru_ixrss=1,
            ru_idrss=2,
            ru_isrss=3,
            ru_minflt=4,
            ru_majflt=5,
            ru_nswap=6,
            ru_inblock=7,
            ru_oublock=8,
            ru_msgsnd=9,
            ru_msgrcv=10,
            ru_nsignals=11,
            ru_nvcsw=12,
            ru_nivcsw=13,
        )
        process = mock.Mock(pid=12345, returncode=None)
        process.wait.return_value = 7
        fake_os = SimpleNamespace(
            name="posix" if supported else "nt", getcwd=lambda: "/fixture-cwd"
        )
        if supported:
            fake_os.wait4 = mock.Mock(return_value=(12345, 7 << 8, usage), side_effect=wait_error)
            fake_os.waitstatus_to_exitcode = lambda status: status >> 8

        def popen(argv, **kwargs):
            kwargs["stdout"].write(b"out\xff\x00\r\n")
            kwargs["stderr"].write(b"err\xfe\x00\r\n")
            self.assertEqual(kwargs["env"], {**measure.BASE_ENVIRONMENT, "FIXTURE": "value"})
            return process

        def thread(*, target, args, **kwargs):
            waiter = mock.Mock()
            waiter.start.side_effect = lambda: target(*args)
            waiter.is_alive.return_value = False
            return waiter

        with (
            mock.patch.object(measure, "os", fake_os),
            mock.patch.object(measure, "sys", SimpleNamespace(platform=platform)),
            mock.patch.object(measure.subprocess, "Popen", side_effect=popen),
            mock.patch.object(measure.threading, "Thread", side_effect=thread),
            mock.patch.object(measure.time, "perf_counter_ns", side_effect=[1000, 1100]),
            mock.patch.object(measure, "_inherited_rss_floor_bytes", return_value=43 * 1024),
        ):
            result = measure._spawn(
                ["fixture", "arg"],
                timeout_seconds=1,
                environment_overrides={"FIXTURE": "value"},
                include_raw=include_raw,
            )
        return result, usage

    def test_raw_native_values_survive_rounding_censoring_and_stderr_decoding(self) -> None:
        for platform, unit in (
            ("linux", "KiB"),
            ("darwin", "bytes"),
            ("freebsd", "platform-native-unvalidated"),
        ):
            with self.subTest(platform=platform):
                result, usage = self.spawn(include_raw=True, platform=platform)
                raw = result["raw_observation"]
                self.assertEqual(result["stdout"], b"out\xff\x00\r\n")
                self.assertEqual(raw["stderr"], b"err\xfe\x00\r\n")
                self.assertEqual(result["stderr"], "err\ufffd\x00\r\n")
                self.assertEqual(result["wall_ns"], 100)
                self.assertEqual(result["exit_code"], 7)
                self.assertIsNone(result["resources"]["peak_rss_bytes"])
                self.assertEqual(result["resources"]["system_cpu_ns"], 0)
                self.assertEqual(raw["wait4"]["rusage"], vars(usage))
                self.assertEqual(raw["wait4"]["status"], 7 << 8)
                self.assertEqual(raw["wait4"]["ru_maxrss_unit"], unit)
                self.assertTrue(raw["wait4"]["completed"])
                self.assertIsNone(raw["wait4"]["error"])
                self.assertEqual(raw["environment"]["FIXTURE"], "value")
                self.assertEqual(raw["cwd"], "/fixture-cwd")
                self.assertEqual(raw["pid"], 12345)

    def test_default_spawn_retains_its_exact_result_shape_and_values(self) -> None:
        plain, _ = self.spawn()
        observed, _ = self.spawn(include_raw=True)
        observed.pop("raw_observation")
        self.assertEqual(plain, observed)
        self.assertEqual(
            set(plain),
            {
                "argv",
                "exit_code",
                "resources",
                "peak_rss_floor_bytes",
                "stderr",
                "stdout",
                "timed_out",
                "wall_ns",
            },
        )

    def test_failed_or_unsupported_wait4_keeps_absence_instead_of_zero(self) -> None:
        for supported in (True, False):
            with self.subTest(supported=supported):
                result, _ = self.spawn(
                    include_raw=True, supported=supported, wait_error=ChildProcessError("fixture")
                )
                raw = result["raw_observation"]["wait4"]
                self.assertEqual(raw["available"], supported)
                self.assertIsNone(raw["rusage"])
                self.assertIsNone(raw["status"])
                self.assertTrue(all(value is None for value in result["resources"].values()))
                self.assertEqual(result["stdout"], b"out\xff\x00\r\n")
                self.assertEqual(result["raw_observation"]["stderr"], b"err\xfe\x00\r\n")
                if supported:
                    self.assertIn("fixture", raw["error"])
                    self.assertIsNone(result["exit_code"])
                else:
                    self.assertIsNone(raw["error"])
                    self.assertIsNone(raw["completed"])
                    self.assertEqual(result["exit_code"], 7)


class RawObservationSinkTests(unittest.TestCase):
    def run_sample(
        self,
        sink,
        *,
        setup=False,
        timed_exit=0,
        setup_exit=0,
        timed_out=False,
        output_failure=False,
        validation_error=None,
        mutation=False,
        events=None,
    ):
        events = [] if events is None else events
        results = []

        def spawn(argv, *, timeout_seconds, environment_overrides=None, **kwargs):
            phase = argv[1]
            events.append(f"spawn:{phase}")
            self.assertEqual(kwargs, {"include_raw": True} if sink is not None else {})
            result = {
                "argv": argv,
                "exit_code": setup_exit if phase == "setup" else timed_exit,
                "timed_out": timed_out if phase == "timed" else False,
                "wall_ns": 100,
                "stdout": b"payload\xff\x00",
                "stderr": "err\ufffd",
                "resources": {field: 1 for field in compare_tools.measure._RESOURCE_FIELDS},
                "peak_rss_floor_bytes": 2,
            }
            result["resources"]["peak_rss_bytes"] = None
            if kwargs:
                result["raw_observation"] = {
                    "stderr": b"err\xfe",
                    "wait4": {"rusage": {"ru_maxrss": 2}},
                }
            results.append(result)
            return result

        def pressure(_regime):
            phase = "before" if "pressure:before" not in events else "after"
            events.append(f"pressure:{phase}")
            return {"fixture": phase}

        def validate(stdout, fingerprint):
            events.append("validate")
            self.assertEqual(stdout, b"payload\xff\x00")
            if validation_error is not None:
                raise validation_error
            return {}, ["oracle rejects"] if output_failure else []

        def retain(context, raw):
            events.append(f"sink:{context['phase']}")
            sink(context, raw)
            if mutation:
                context["tool"] = "forged"
                if context["host_pressure"]:
                    context["host_pressure"]["before"]["fixture"] = "forged"
                raw["stdout"] = b"forged"
                raw["resources"]["user_cpu_ns"] = 999
                raw["raw_observation"]["wait4"]["rusage"]["ru_maxrss"] = 999

        contract = compare_tools.ToolContract(
            name="fixture",
            work_class="fixture",
            description="fixture",
            argv=("{binary}", "timed"),
            version_argv=(),
            setup_argv=("{binary}", "setup") if setup else (),
            stdout_metrics=validate,
        )
        with (
            mock.patch.object(compare_tools.measure, "_spawn", side_effect=spawn),
            mock.patch.object(
                compare_tools.measure, "_host_pressure_snapshot", side_effect=pressure
            ),
        ):
            sample = compare_tools._run_one(
                compare_tools.Tool("arm", contract, Path("fixture")),
                pair="other",
                ordinal=-1,
                warmup=True,
                root=Path("fixture"),
                summary_oracle={},
                host_regime=compare_tools.measure.HostRegime("uncontrolled", {}),
                timeout_seconds=1,
                observation_sink=retain if sink is not None else None,
            )
        return sample, events, results

    def test_callbacks_are_outside_pressure_observation_and_before_validation(self) -> None:
        retained = []
        sample, events, _ = self.run_sample(
            lambda context, raw: retained.append((context, raw)), setup=True
        )
        self.assertTrue(sample["valid"])
        self.assertEqual(
            events,
            [
                "spawn:setup",
                "sink:setup",
                "pressure:before",
                "spawn:timed",
                "pressure:after",
                "sink:timed",
                "validate",
            ],
        )
        self.assertEqual([context["phase"] for context, raw in retained], ["setup", "timed"])
        for context, raw in retained:
            self.assertEqual(context["pair"], "other")
            self.assertEqual(context["tool"], "arm")
            self.assertEqual(context["ordinal"], -1)
            self.assertTrue(context["warmup"])
            self.assertEqual(raw["raw_observation"]["stderr"], b"err\xfe")
        self.assertIsNone(retained[0][0]["host_pressure"])
        self.assertEqual(retained[1][0]["host_pressure"], sample["host_pressure"])

    def test_invalid_samples_keep_raw_bytes_exit_and_uncensored_counters(self) -> None:
        for options in (
            {"timed_exit": 3},
            {"timed_out": True},
            {"output_failure": True},
            {"setup": True, "setup_exit": 5},
        ):
            with self.subTest(options=options):
                retained = []
                sample, _, results = self.run_sample(
                    lambda context, raw, retained=retained: retained.append((context, raw)),
                    **options,
                )
                self.assertFalse(sample["valid"])
                self.assertTrue(all(value is None for value in sample["metrics"].values()))
                self.assertEqual([raw for context, raw in retained], results)
                self.assertEqual(retained[-1][1]["resources"]["user_cpu_ns"], 1)
                self.assertEqual(
                    retained[-1][1]["raw_observation"]["wait4"]["rusage"]["ru_maxrss"], 2
                )

    def test_retention_errors_abort_instead_of_returning_a_sample(self) -> None:
        for setup in (True, False):
            with self.subTest(setup=setup):
                observed = []
                events = []
                failure = OSError("retention unavailable")

                def refusing(context, raw, observed=observed, failure=failure):
                    observed.append(context["phase"])
                    raise failure

                phase = "setup" if setup else "timed"
                with self.assertRaisesRegex(
                    compare_tools.ComparisonError, f"cannot retain {phase}"
                ) as caught:
                    self.run_sample(refusing, setup=setup, events=events)
                self.assertIs(caught.exception.__cause__, failure)
                self.assertEqual(observed, [phase])
                self.assertNotIn("validate", events)
                if setup:
                    self.assertEqual(events, ["spawn:setup", "sink:setup"])

    def test_callback_mutations_cannot_change_validation_or_sample_values(self) -> None:
        plain, _, _ = self.run_sample(None, setup=True)
        observed, _, results = self.run_sample(lambda context, raw: None, setup=True, mutation=True)
        self.assertEqual(observed, plain)
        self.assertTrue(
            all(
                result["raw_observation"]["wait4"]["rusage"]["ru_maxrss"] == 2 for result in results
            )
        )

    def test_validator_exception_leaves_the_raw_invocation_with_the_sink(self) -> None:
        retained = []
        with self.assertRaisesRegex(ValueError, "malformed output"):
            self.run_sample(
                lambda context, raw: retained.append((context, raw)),
                validation_error=ValueError("malformed output"),
            )
        self.assertEqual(len(retained), 1)
        self.assertEqual(retained[0][1]["stdout"], b"payload\xff\x00")

    def test_cancellation_is_not_swallowed(self) -> None:
        def cancel(context, raw):
            raise KeyboardInterrupt

        with self.assertRaises(KeyboardInterrupt):
            self.run_sample(cancel)


if __name__ == "__main__":
    unittest.main()

"""Derive compact native artifacts from in-memory archived evidence and checked replay."""

from __future__ import annotations

import copy
import gzip
import hashlib
import json
import sys
import unittest
from pathlib import Path

if __package__ in {None, ""}:
    sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from pydantic import ValidationError  # noqa: E402

from benchmarks.realtree import native_experiment as experiment  # noqa: E402
from test_native_frontends import SOURCES, build_receipt, receipts  # noqa: E402
from test_native_replay import check, run  # noqa: E402

PREFIX = "docs/project/experiments/evidence/exp-237"


def inputs(document=None, *, build_raw=None):
    document = run() if document is None else document
    original, entity = receipts()
    evidence = {
        "run": (f"{PREFIX}/run.json.gz", gzip.compress(json.dumps(document).encode(), mtime=0)),
        "original_qualification": (f"{PREFIX}/original.json", original),
        "entity_qualification": (f"{PREFIX}/entities.json.gz", gzip.compress(entity, mtime=0)),
    }
    if build_raw is not None:
        evidence["build_receipt"] = (
            f"{PREFIX}/build.json.gz", gzip.compress(build_raw, mtime=0),
        )
    return document, {
        "replay": check(document, build_raw=build_raw), "evidence": evidence,
        "experiment_id": "exp-237", "title": "Exact native component comparison", "hypotheses": ["H-native"],
        "control": "Oxc authored declarations", "candidate": "SWC Next authored declarations",
        "decision": "baseline", "reason": "Record the controlled exploratory component comparison.",
        "corpus_provenance": "Pinned original source inventory with archived qualifications.",
        "corpus_reconstructible": True,
    }


class NativeExperimentTests(unittest.TestCase):
    def test_stages_aggregate_inner_rounds_with_one_sample_per_child_and_exact_rates(self):
        def change(fixture, observed):
            arm = fixture.calls[-1][2]
            occurrence = sum(call[2] == arm for call in fixture.calls)
            # Warmup is deliberately different and must not enter either distribution.
            totals = {"oxc": [2, 10, 40, 100, 200], "swc-next": [2, 20, 30, 50, 250]}[arm]
            value = totals[occurrence - 1]
            report = json.loads(observed["stdout"])
            report["samples"] = [
                {"parseNs": value // 2, "parseAndEntitiesNs": value,
                    "parseAndEntitiesAndAstDropNs": value + 1},
                {"parseNs": value - value // 2, "parseAndEntitiesNs": value,
                    "parseAndEntitiesAndAstDropNs": value + 1},
            ]
            observed["wall_ns"] = 1000
            observed["stdout"] = json.dumps(report).encode()

        document, kwargs = inputs(run(change=change, trials=4))
        payload = experiment.from_run(document, **kwargs)
        evidence = payload["stage_evidence"]
        self.assertEqual(evidence["aggregation"], "serial-total-per-child-v1")
        self.assertEqual(evidence["inner_rounds"], 2)
        source_bytes = sum(map(len, SOURCES.values()))
        self.assertEqual(evidence["source_bytes_per_round"], source_bytes)
        self.assertEqual(evidence["source_bytes_per_child"], 2 * source_bytes)
        self.assertEqual(evidence["source_manifest_sha256"], payload["subject"]["source_manifest_sha256"])
        stage = evidence["stages"]["parse"]
        self.assertEqual(stage["endpoint"], "parseNs")
        wall = stage["wall_ns"]
        self.assertEqual((wall["control_median"], wall["candidate_median"]), (70, 40))
        # Paired ratios [100%, -25%, -50%, 25%] differ from the ratio of arm medians.
        self.assertEqual((wall["pairs"], wall["control_samples"], wall["change_pct"]), (4, 4, 0))
        self.assertEqual((wall["ci95_low_pct"], wall["ci95_high_pct"]), (-50, 100))
        rates = stage["throughput_mib_s"]
        self.assertAlmostEqual(rates["control_median"], 2 * source_bytes * 1e9 / 2**20 * (1/40 + 1/100) / 2)
        self.assertAlmostEqual(rates["candidate_median"], 2 * source_bytes * 1e9 / 2**20 * (1/30 + 1/50) / 2)
        self.assertEqual((rates["control_samples"], rates["candidate_samples"]), (4, 4))
        self.assertEqual(evidence["stages"]["parse_and_entities"]["wall_ns"]["control_median"], 140)
        self.assertEqual(evidence["stages"]["through_ast_drop"]["wall_ns"]["control_median"], 142)

    def test_builder_is_deterministic_compact_and_binds_stored_and_payload_bytes(self):
        document, kwargs = inputs()
        first = experiment.from_run(document, **kwargs, commit="a" * 40)
        second = experiment.from_run(document, **kwargs, commit="a" * 40)
        self.assertEqual(first, second)
        self.assertEqual(first["subject"]["files"], 2)
        self.assertEqual(first["subject"]["source_bytes"], sum(map(len, SOURCES.values())))
        self.assertEqual(first["subject"]["entities"], 1)
        self.assertEqual(first["subject"]["zero_entity_files"], 1)
        self.assertIsNone(first["method"]["build"])
        self.assertIsNone(first["method"]["executable_size_bytes"])
        self.assertEqual(first["method"]["build_binding"], "absent")
        self.assertEqual(first["verdict"]["kept"], "neither")
        self.assertEqual(first["verdict"]["commit"], "a" * 40)
        self.assertFalse(first["claim_grade"])
        self.assertNotIn("empty.ts", json.dumps(first))
        self.assertNotIn("member.ts", json.dumps(first))
        reference = first["bindings"]["run"]
        raw = kwargs["evidence"]["run"][1]
        self.assertEqual(reference["sha256"], hashlib.sha256(raw).hexdigest())
        self.assertEqual(reference["payload_sha256"], hashlib.sha256(gzip.decompress(raw)).hexdigest())
        self.assertEqual(reference["encoding"], "gzip-json")
        original = first["bindings"]["original_qualification"]
        self.assertEqual(original["sha256"], original["payload_sha256"])
        metric = first["results"][0]["metrics"]["wall_ns"]
        self.assertEqual((metric["control_median"], metric["candidate_median"], metric["pairs"]), (200, 180, 3))
        self.assertEqual(metric["change_pct"], -10)
        self.assertEqual(first["verdict"]["change_pct"], metric["change_pct"])
        self.assertEqual(experiment.NativeComponentExperiment.model_validate(first).model_dump(mode="json"), first)

    def test_one_or_two_pairs_retain_arm_medians_without_invented_changes(self):
        for trials in (1, 2):
            document, kwargs = inputs(run(trials=trials))
            payload = experiment.from_run(document, **kwargs)
            metric = payload["results"][0]["metrics"]["wall_ns"]
            self.assertEqual(metric["pairs"], trials)
            self.assertEqual(metric["control_samples"], trials)
            self.assertEqual(metric["control_median"], 200)
            for key in ("change_pct", "ci95_low_pct", "ci95_high_pct"):
                self.assertIsNone(metric[key])
            self.assertIsNone(payload["verdict"]["change_pct"])
            for stage in payload["stage_evidence"]["stages"].values():
                self.assertEqual(stage["wall_ns"]["pairs"], trials)
                self.assertIsNone(stage["wall_ns"]["change_pct"])
                self.assertIsNone(stage["wall_ns"]["ci95_low_pct"])
                self.assertEqual(stage["throughput_mib_s"]["control_samples"], trials)
            metric["change_pct"] = 0.0
            with self.assertRaises(ValidationError):
                experiment.NativeComponentExperiment.model_validate(payload)

    def test_zero_control_values_do_not_count_towards_percentage_pairs(self):
        def change(fixture, observed):
            if fixture.calls[-1][2] == "oxc":
                occurrence = sum(call[2] == "oxc" for call in fixture.calls)
                if occurrence in (2, 3):
                    observed["resources"]["system_cpu_ns"] = 0

        document, kwargs = inputs(run(change=change))
        payload = experiment.from_run(document, **{**kwargs, "primary_metric": "system_cpu_ns"})
        metric = payload["results"][0]["metrics"]["system_cpu_ns"]
        self.assertEqual((metric["control_samples"], metric["candidate_samples"]), (3, 3))
        self.assertEqual((metric["control_median"], metric["candidate_median"]), (0, 20))
        self.assertEqual(metric["pairs"], 1)
        self.assertEqual(metric["direction"], "unknown")
        for key in ("change_pct", "ci95_low_pct", "ci95_high_pct"):
            self.assertIsNone(metric[key])
        self.assertIsNone(payload["verdict"]["change_pct"])

    def test_published_direction_is_derived_from_the_retained_interval(self):
        def change(fixture, observed):
            observed["wall_ns"] = 1_000_000 if fixture.calls[-1][2] == "oxc" else 999_999

        document, kwargs = inputs(run(change=change))
        comparison = document["statistics"][experiment.collector.JOB]["comparisons"]["swcNext_vs_oxc"]
        self.assertEqual(comparison["metrics"]["wall_ns"]["direction"], "improved")
        payload = experiment.from_run(document, **kwargs)
        metric = payload["results"][0]["metrics"]["wall_ns"]
        self.assertEqual((metric["ci95_low_pct"], metric["ci95_high_pct"]), (0.0, 0.0))
        self.assertEqual(metric["pairs"], 3)
        self.assertEqual(metric["direction"], "unclear")

    def test_inconclusive_diagnostics_do_not_become_a_verdict_headline(self):
        def change(fixture, observed):
            if len(fixture.calls) == 3:
                observed["resources"]["peak_rss_bytes"] = None
        document, kwargs = inputs(run(change=change, trials=4))
        payload = experiment.from_run(document, **{**kwargs, "decision": "rejected"})
        result = payload["results"][0]
        self.assertEqual(result["cell_status"], "inconclusive")
        self.assertEqual(result["quarantine"], "invalid-pairs")
        self.assertEqual(result["invalid_samples"], 2)
        self.assertEqual(result["metrics"]["wall_ns"]["pairs"], 3)
        self.assertIsNotNone(result["metrics"]["wall_ns"]["change_pct"])
        self.assertIsNone(payload["verdict"]["change_pct"])
        self.assertTrue(any("censored" in reason for reason in result["sample_reasons"]))
        self.assertEqual(payload["stage_evidence"]["cell_status"], "inconclusive")
        for stage in payload["stage_evidence"]["stages"].values():
            self.assertEqual(stage["wall_ns"]["pairs"], 3)
            self.assertEqual(stage["throughput_mib_s"]["control_samples"], 3)
        payload["verdict"]["change_pct"] = result["metrics"]["wall_ns"]["change_pct"]
        with self.assertRaises(ValidationError):
            experiment.NativeComponentExperiment.model_validate(payload)

    def test_empty_interrupted_cell_is_recordable_without_fake_measurements(self):
        calls = 0
        def verify():
            nonlocal calls
            calls += 1
            if calls == 2:
                raise ValueError("injected identity interruption")
        document, kwargs = inputs(run(verify=verify))
        payload = experiment.from_run(document, **{**kwargs, "decision": "blocked"})
        result = payload["results"][0]
        self.assertEqual(result["quarantine"], "whole-cell")
        self.assertEqual(result["observed_samples"], 0)
        self.assertTrue(result["invalidation_reasons"])
        self.assertTrue(all(value["control_median"] is None for value in result["metrics"].values()))
        self.assertIsNone(payload["verdict"]["change_pct"])
        for stage in payload["stage_evidence"]["stages"].values():
            self.assertIsNone(stage["wall_ns"]["control_median"])
            self.assertIsNone(stage["throughput_mib_s"]["candidate_median"])
            self.assertEqual(stage["wall_ns"]["pairs"], 0)

    def test_optional_build_summary_and_gzip_reference_come_from_bound_receipt(self):
        raw = build_receipt()
        document = run(build_receipt_raw=raw, build_receipt_sha256=hashlib.sha256(raw).hexdigest(),
            executable_size_bytes=len(b"pinned executable identity"))
        document, kwargs = inputs(document, build_raw=raw)
        payload = experiment.from_run(document, **kwargs)
        observed = json.loads(raw)
        self.assertEqual(payload["method"]["build"]["manifest_id"], observed["manifest_id"])
        self.assertEqual(payload["method"]["build"]["reported_profile"], observed["build"]["reported_profile"])
        self.assertEqual(payload["method"]["executable_size_bytes"], observed["executable"]["size_bytes"])
        self.assertEqual(payload["bindings"]["build_receipt"]["payload_sha256"], hashlib.sha256(raw).hexdigest())
        self.assertFalse(payload["claim_grade"])
        self.assertEqual(payload["verdict"]["kept"], "neither")

    def test_local_issuer_hook_cannot_be_archived_without_a_receipt(self):
        document, kwargs = inputs()
        kwargs["replay"] = check(document, hook=lambda _: None)
        self.assertTrue(kwargs["replay"].collector_hook_checked)
        with self.assertRaisesRegex(ValueError, "issuer hooks have no archived verification receipt"):
            experiment.from_run(document, **kwargs)

    def test_evidence_payloads_and_roles_cannot_be_substituted(self):
        document, kwargs = inputs()
        for role in ("run", "original_qualification", "entity_qualification"):
            altered = copy.deepcopy(kwargs)
            path, raw = altered["evidence"][role]
            payload = experiment.evidence_payload(path, raw) + b" "
            altered["evidence"][role] = (path, gzip.compress(payload, mtime=0)
                if path.endswith(".gz") else payload)
            if role == "run":
                # Whitespace still describes the same JSON run and receives its own exact hash.
                result = experiment.from_run(document, **altered)
                self.assertNotEqual(result["bindings"]["run"]["sha256"],
                    experiment.from_run(document, **kwargs)["bindings"]["run"]["sha256"])
            else:
                with self.assertRaises(ValueError):
                    experiment.from_run(document, **altered)
        altered = copy.deepcopy(kwargs)
        altered["evidence"]["build_receipt"] = (f"{PREFIX}/later.json", b"{}")
        with self.assertRaises(ValueError):
            experiment.from_run(document, **altered)
        wrong_run = copy.deepcopy(document)
        wrong_run["started_utc"] = "2026-01-01T00:00:00Z"
        with self.assertRaisesRegex(ValueError, "archived raw run"):
            experiment.from_run(wrong_run, **kwargs)
        for path in ("/private/run.json", "../run.json", "a/../run.json", "C:/run.json", "bad\\run.json"):
            with self.assertRaises(ValueError):
                experiment.evidence_reference(path, b"{}")
        with self.assertRaises(ValueError):
            experiment.evidence_reference("broken.json.gz", b"not-gzip")

    def test_model_refuses_promotion_engine_fields_and_inconsistent_metrics(self):
        document, kwargs = inputs()
        payload = experiment.from_run(document, **kwargs)
        for mutate in (
            lambda value: value.update(claim_grade=True),
            lambda value: value.update(claim_grade=0),
            lambda value: value.update(phase="held-out"),
            lambda value: value["subject"].update(tree_entries=2),
            lambda value: value["method"].update(interleaved=1),
            lambda value: value["method"].update(native_passes_per_child=99),
            lambda value: value["verdict"].update(decision="accepted"),
            lambda value: value["verdict"].update(kept="candidate"),
            lambda value: value["verdict"].update(change_pct=999),
            lambda value: value["results"][0]["metrics"]["wall_ns"].update(pairs=2),
            lambda value: value["results"][0]["metrics"]["wall_ns"].update(ci95_low_pct=None),
            lambda value: value["results"][0]["metrics"]["wall_ns"].update(direction="regressed"),
            lambda value: value["results"][0]["metrics"]["wall_ns"].update(control_median=float("nan")),
            lambda value: value["stage_evidence"].update(source_bytes_per_child=1),
            lambda value: value["stage_evidence"].update(source_bytes_per_round=1, source_bytes_per_child=2),
            lambda value: value["stage_evidence"].update(source_manifest_sha256="f" * 64),
            lambda value: value["stage_evidence"].update(inner_rounds=1),
            lambda value: value["stage_evidence"].update(cell_status="inconclusive"),
            lambda value: value["stage_evidence"]["stages"]["parse"].update(endpoint="parseAndEntitiesNs"),
            lambda value: value["stage_evidence"]["stages"]["parse"].update(cpu_ns=1),
            lambda value: value["stage_evidence"]["stages"]["parse"]["wall_ns"].update(pairs=4),
            lambda value: value["stage_evidence"]["stages"]["parse"]["throughput_mib_s"].update(control_samples=4),
            lambda value: value["stage_evidence"]["stages"]["parse"]["throughput_mib_s"].update(candidate_median=None),
        ):
            altered = copy.deepcopy(payload)
            mutate(altered)
            with self.assertRaises(ValidationError):
                experiment.NativeComponentExperiment.model_validate(altered)

    def test_cargo_debug_info_matches_final_receipt_contract(self):
        base = {"opt_level": "3", "debuginfo": None, "debug_assertions": False,
            "overflow_checks": False, "test": False}
        for value in (None, 0, 1, 2, "line-directives-only", "line-tables-only"):
            self.assertEqual(experiment.CargoProfile.model_validate({**base, "debuginfo": value}).debuginfo, value)
        for value in (True, False, -1, 3, "full", "2"):
            with self.assertRaises(ValidationError):
                experiment.CargoProfile.model_validate({**base, "debuginfo": value})

    def test_pydantic_schema_generation_keeps_native_types_separate(self):
        schema = experiment.NativeComponentExperiment.model_json_schema()
        json.dumps(schema, allow_nan=False)
        self.assertEqual(schema["properties"]["kind"]["const"], "native-component")
        self.assertEqual(schema["properties"]["claim_grade"]["const"], False)
        self.assertNotIn("tree_entries", schema["$defs"]["Subject"]["properties"])
        self.assertIn("string", {row.get("type") for row in schema["$defs"]["CargoProfile"]["properties"]["debuginfo"]["anyOf"]})


if __name__ == "__main__":
    unittest.main()

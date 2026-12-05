"""Exercise the collector with in-memory source, host, and process observations."""

from __future__ import annotations

import io
import json
import unittest
from contextlib import contextmanager
from pathlib import Path
from unittest import mock

from benchmarks.realtree import measure
from benchmarks.realtree import native_frontends as native

ROOT = Path("/fixture-corpus")
PROBE = Path("/fixture-probe")
PROBE_BYTES = b"pinned executable identity"
SOURCES = {"empty.ts": b"", "member.ts": "function café() {}".encode()}


def receipts():
    records = {"empty.ts": [], "member.ts": [
        {"kind": "function", "name": "café", "start": 9, "end": 14, "owner": None},
    ]}
    manifest = b"".join(
        f'{json.dumps(path)}\t{native._sha256(raw)}\n'.encode() for path, raw in SOURCES.items()
    )
    original = {
        "schema": 1, "language": "typescript", "sourceManifestSha256": native._sha256(manifest),
        "candidate": {"protocol": "source-bytes-stdin", "executableSha256": native._sha256(PROBE_BYTES)},
        "summary": {"files": 2},
        "authoredEntityComparison": {
            "oracle": {"name": "typescript", "version": "5.9.3"},
            "summary": {"exactCompleteFiles": 2, "nativeFacts": 1},
        },
        "cases": [{
            "source": path, "bytes": len(raw), "sha256": native._sha256(raw), "complete": True,
            "authoredEntities": {"nativeFacts": len(records[path]), "matched": len(records[path]),
                "missing": [], "extra": [], "metadataDisagreements": [], "orderMismatch": False},
        } for path, raw in SOURCES.items()],
    }
    original_raw = json.dumps(original).encode()
    entity = {
        "schema": 1, "scope": "pinned-whole-file-entity-parity-only",
        "projection": "js-ts-authored-entities-v1", "language": "typescript",
        "sourceManifestSha256": original["sourceManifestSha256"],
        "originalQualificationSha256": native._sha256(original_raw),
        "candidate": {"executableSha256": native._sha256(PROBE_BYTES), "oxc": "0.159.0", "swcNext": "0.7.0"},
        "oracle": {"name": "typescript", "version": "5.9.3"},
        "summary": {"files": 2, "exactFiles": 2, "disagreements": 0, "entities": 1, "zeroEntityFiles": 1},
        "files": [{
            "source": path, "bytes": len(raw), "sha256": native._sha256(raw), "status": "exact",
            "expectedEntities": len(records[path]), "entities": records[path],
        } for path, raw in SOURCES.items()],
    }
    return original_raw, json.dumps(entity).encode()


def workload():
    return native.bind_qualifications(*receipts(), native._sha256(PROBE_BYTES), SOURCES.__getitem__)


def build_receipt():
    target = "aarch64-apple-darwin"
    root, directory = Path("/fixture-build-source"), Path("/fixture-build-target")
    state = {
        "source": {
            "revision": "a" * 40, "tree": "b" * 40, "native_tree": "c" * 40,
            "clean": True, "url": "https://github.com/jlevy/fdu",
        },
        "native": {
            "manifest_sha256": "d" * 64, "lock_sha256": "e" * 64,
            "package": "fdu-native-frontend-probes", "version": "0.1.0",
            "declared_features": ["javascript", "python", "rust", "swc-next-benchmark"],
        },
        "toolchain": {"rustc": f"rustc 1.100.0\nhost: {target}",
            "cargo": "cargo 1.100.0", "host": target},
    }
    artifact = {
        "reason": "compiler-artifact",
        "target": {"name": "javascript-probe", "kind": ["bin"],
            "src_path": str(root / native.native_build.NATIVE / "src/bin/javascript.rs")},
        "executable": str(directory / target / "release/javascript-probe"),
        "features": state["native"]["declared_features"], "fresh": False,
        "profile": {"opt_level": "3", "debuginfo": 0, "debug_assertions": False,
            "overflow_checks": False, "test": False},
    }
    document = native.native_build.build(root, directory, target=target,
        observers=native.native_build.Observers(
            lambda root: state,
            lambda argv, root: '\n'.join(json.dumps(row) for row in (
                artifact, {"reason": "build-finished", "success": True},
            )),
            lambda path: {"sha256": native._sha256(PROBE_BYTES), "size_bytes": len(PROBE_BYTES)},
        ))
    return json.dumps(document).encode()


def pressure():
    return {"system": "Darwin", "cpu_busy_pct": 1.0, "power_source": "AC", "thermal_pressure": "normal"}


def provenance():
    return {
        "host": {"system": "Darwin", "arch": "arm64", "class_id": "h" * 64,
            "cpu_model": "Fixture CPU", "cpu_count": 8, "memory_bytes": 16 * 1024**3,
            "release": "fixture", "virtualization": measure.BARE_METAL,
            "power": {"source": "AC"}, "thermal": {"pressure": "normal"}},
        "filesystem": {"type": "apfs"}, "harness_source": {"clean": True},
        "collectors": {"process_rusage": {"supported": True}},
    }


class Fixtures:
    def __init__(self):
        self.corpus = workload()
        self.calls = []
        self.pressure_calls = 0

    @contextmanager
    def regime(self, name, workers):
        yield measure.HostRegime(name, pressure())

    def snapshot(self, regime):
        self.pressure_calls += 1
        return pressure()

    def report(self, backend, inner_rounds):
        return {
            "schema": 1, "scope": "native-single-backend-authored-entities-instrument",
            "projection": "js-ts-authored-entities-v1", "backend": backend,
            "backendVersion": native.VERSIONS[backend], "claimGrade": False, "checksum": "fnv1a64",
            **native.NATIVE_METADATA,
            "preflightPasses": 1, "warmupPasses": 1,
            "files": [{"path": str(ROOT / file.path), "bytes": file.bytes,
                "sourceChecksum": file.source_checksum, "entityCount": file.entities,
                "entityChecksum": file.entity_checksum, "language": "ts",
                "sourceType": "unambiguous"} for file in self.corpus.files],
            "samples": [{"parseNs": 1, "parseAndEntitiesNs": 2,
                "parseAndEntitiesAndAstDropNs": 3} for _ in range(inner_rounds)],
        }

    def spawn(self, argv, **kwargs):
        self.calls.append(argv)
        backend = "oxc" if argv[2] == "oxc" else "swcNext"
        return {
            "stdout": json.dumps(self.report(backend, int(argv[3]))).encode(), "stderr": "",
            "timed_out": False, "exit_code": 0, "wall_ns": 200 if backend == "oxc" else 180,
            "peak_rss_floor_bytes": 100,
            "resources": {"user_cpu_ns": 100, "system_cpu_ns": 20, "peak_rss_bytes": 1000,
                "major_faults": 0, "minor_faults": 1, "voluntary_context_switches": 1,
                "involuntary_context_switches": 0},
        }

    def run(self, *, spawn=None, snapshot=None, host=None, verify=None, **settings):
        return native.run_collector(
            self.corpus, probe=PROBE, root=ROOT, verify_state=verify or (lambda: None),
            observers=native.Observers(spawn or self.spawn, snapshot or self.snapshot, self.regime,
                host or (lambda root: provenance())),
            **{"host_regime": "quiet", "trials": 3, "warmups": 1, "inner_rounds": 2, **settings},
        )


class NativeFrontendTests(unittest.TestCase):
    def test_both_receipts_and_every_original_are_required(self):
        original_raw, entity_raw = receipts()
        corpus = workload()
        self.assertEqual([file.path for file in corpus.files], ["empty.ts", "member.ts"])
        self.assertEqual(corpus.files[0].entity_checksum, native._receipt_contract().fnv1a64(b'{"entities":[]}'))
        for mutate in (
            lambda value: value.update(originalQualificationSha256="substituted"),
            lambda value: value["candidate"].update(executableSha256="substituted"),
            lambda value: value["files"].pop(0),
            lambda value: value["files"][1].update(status="source_refused"),
            lambda value: value["files"][1]["entities"][0].update(owner=99),
        ):
            damaged = json.loads(entity_raw)
            mutate(damaged)
            with self.assertRaises(native.CollectionError):
                native.bind_qualifications(original_raw, json.dumps(damaged).encode(), native._sha256(PROBE_BYTES), SOURCES.__getitem__)
        with self.assertRaisesRegex(native.CollectionError, "source changed"):
            native.bind_qualifications(original_raw, entity_raw, native._sha256(PROBE_BYTES), lambda path: b"changed")
        for mutate in (
            lambda value: value["cases"][1].update(complete=False),
            lambda value: value["cases"][1]["authoredEntities"].update(matched=0),
            lambda value: value["cases"][0]["authoredEntities"].update(orderMismatch=None),
        ):
            damaged = json.loads(original_raw)
            mutate(damaged)
            with self.assertRaisesRegex(native.CollectionError, "exact original"):
                native.bind_qualifications(json.dumps(damaged).encode(), entity_raw,
                    native._sha256(PROBE_BYTES), SOURCES.__getitem__)

    def test_alternating_whole_children_keep_exact_digests_and_path_redaction(self):
        fixture = Fixtures()
        document = fixture.run()
        self.assertEqual([argv[2] for argv in fixture.calls], [
            "swc-next", "oxc", "oxc", "swc-next", "swc-next", "oxc", "oxc", "swc-next",
        ])
        self.assertEqual(document["cell_status"], "complete")
        self.assertFalse(document["claim_grade"])
        self.assertEqual(document["provenance"]["native_build"]["status"], "absent")
        self.assertIsNone(document["provenance"]["native_build"]["receipt"])
        self.assertEqual(document["invalid_samples"], 0)
        self.assertEqual(len(document["samples"]), 8)
        self.assertEqual(document["conditions"]["native_passes_per_child"], 4)
        self.assertNotIn(str(ROOT), json.dumps(document))
        self.assertEqual(document["observations"][0]["raw_metrics"]["cpu_ns"], 120)
        comparison = document["statistics"][native.JOB]["comparisons"]["swcNext_vs_oxc"]
        self.assertEqual(comparison["metrics"]["wall_ns"]["pairs"], 3)
        self.assertFalse(comparison["qualification"]["confirmable"])

    def test_pinned_build_receipt_is_retained_without_promoting_the_run(self):
        fixture = Fixtures()
        raw = build_receipt()
        document = fixture.run(
            build_receipt_raw=raw, build_receipt_sha256=native._sha256(raw),
            executable_size_bytes=len(PROBE_BYTES),
        )
        binding = document["provenance"]["native_build"]
        self.assertEqual(binding["status"], "externally-pinned-at-start")
        self.assertEqual(binding["receipt_sha256"], native._sha256(raw))
        self.assertEqual(binding["receipt"], json.loads(raw))
        self.assertFalse(document["claim_grade"])
        self.assertFalse(binding["receipt"]["claim_grade"])
        self.assertEqual(document["evidence_class"], "controlled-exploratory")
        self.assertEqual(document["cell_status"], "complete")
        self.assertEqual(document["observations"][0]["raw_metrics"]["cpu_ns"], 120)
        self.assertNotIn("/fixture-build-source", json.dumps(document))
        self.assertNotIn("/fixture-build-target", json.dumps(document))

    def test_bad_or_half_build_binding_refuses_before_any_observation(self):
        raw = build_receipt()
        for settings in (
            {"build_receipt_raw": raw},
            {"build_receipt_sha256": native._sha256(raw)},
            {"build_receipt_raw": raw, "build_receipt_sha256": "f" * 64,
                "executable_size_bytes": len(PROBE_BYTES)},
            {"build_receipt_raw": raw, "build_receipt_sha256": native._sha256(raw)},
            {"build_receipt_raw": raw, "build_receipt_sha256": native._sha256(raw),
                "executable_size_bytes": len(PROBE_BYTES) + 1},
        ):
            with self.subTest(settings=settings.keys()):
                fixture = Fixtures()
                observed = mock.Mock(side_effect=AssertionError("observation started"))
                with self.assertRaises(native.CollectionError):
                    fixture.run(host=observed, verify=observed, **settings)
                observed.assert_not_called()
                self.assertEqual(fixture.calls, [])
                self.assertEqual(fixture.pressure_calls, 0)
        fixture = Fixtures()
        altered = json.loads(raw)
        altered["executable"]["sha256"] = "f" * 64
        altered["manifest_id"] = native.provenance._manifest_id(altered)
        altered_raw = json.dumps(altered).encode()
        with self.assertRaises(native.CollectionError):
            fixture.run(build_receipt_raw=altered_raw,
                build_receipt_sha256=native._sha256(altered_raw),
                executable_size_bytes=len(PROBE_BYTES))
        self.assertEqual(fixture.calls, [])

    def test_build_receipt_mutation_stops_collection_and_quarantines_the_cell(self):
        original_raw, entity_raw = receipts()
        raw = build_receipt()
        build_path = Path("/fixture-build-receipt.json")
        contents = {
            str(PROBE): PROBE_BYTES, "/original.json": original_raw, "/entities.json": entity_raw,
            str(build_path): raw, **{str(ROOT / name): value for name, value in SOURCES.items()},
        }
        fixture = Fixtures()
        real_run = native.run_collector

        def spawn(argv, **kwargs):
            outcome = fixture.spawn(argv, **kwargs)
            if len(fixture.calls) == 3:
                contents[str(build_path)] = raw + b" "
            return outcome

        def run(corpus, **kwargs):
            return real_run(corpus, **kwargs, observers=native.Observers(
                spawn, fixture.snapshot, fixture.regime, lambda root: provenance(),
            ))

        with (
            mock.patch.object(Path, "resolve", lambda path, **kwargs: path),
            mock.patch.object(Path, "read_bytes", lambda path: contents[str(path)]),
            mock.patch.object(Path, "is_file", lambda path: True),
            mock.patch.object(native.os, "walk", return_value=[(str(ROOT), [], list(SOURCES))]),
            mock.patch.object(native, "run_collector", side_effect=run),
        ):
            document = native.collect(
                probe=PROBE, source=ROOT, qualification=Path("/original.json"),
                entity_qualification=Path("/entities.json"), build_receipt=build_path,
                build_receipt_sha256=native._sha256(raw), host_regime="quiet", inner_rounds=2,
                warmups=1, trials=3,
            )
        self.assertEqual(len(fixture.calls), 3)
        self.assertEqual(document["cell_status"], "inconclusive")
        self.assertTrue(all(not row["valid"] for row in document["samples"]))
        self.assertTrue(all(row["metrics"]["wall_ns"] is None for row in document["samples"]))
        self.assertEqual(document["observations"][2]["raw_metrics"]["cpu_ns"], 120)
        self.assertTrue(any("build receipt identity changed" in value
            for value in document["invalidation_reasons"]))
        self.assertEqual(document["provenance"]["native_build"]["receipt"], json.loads(raw))
        self.assertNotIn(str(build_path), json.dumps(document))

    def test_build_receipt_cli_pair_and_api_pair_are_explicit(self):
        base = {
            "probe": PROBE, "source": ROOT, "qualification": Path("/original.json"),
            "entity_qualification": Path("/entities.json"), "host_regime": "quiet",
            "inner_rounds": 2,
        }
        for settings in ({"build_receipt": Path("/build.json")},
            {"build_receipt_sha256": "f" * 64}):
            with mock.patch.object(Path, "resolve", side_effect=AssertionError("file observed")):
                with self.assertRaises(native.CollectionError):
                    native.collect(**base, **settings)
        stdout = io.StringIO()
        with (
            mock.patch.object(native, "collect", return_value={"cell_status": "complete"}) as collect,
            mock.patch("sys.stdout", stdout),
        ):
            self.assertEqual(native.main([
                "--probe", str(PROBE), "--source", str(ROOT),
                "--qualification", "/original.json", "--entity-qualification", "/entities.json",
                "--host-regime", "quiet", "--inner-rounds", "2",
                "--build-receipt", "/build.json", "--build-receipt-sha256", "f" * 64,
            ]), 0)
        self.assertEqual(collect.call_args.kwargs["build_receipt"], Path("/build.json"))
        self.assertEqual(collect.call_args.kwargs["build_receipt_sha256"], "f" * 64)

    def test_unvalidated_native_extras_are_not_retained_or_serialized(self):
        fixture = Fixtures()
        private_path = "/private/unvalidated/debug-path"

        def spawn(argv, **kwargs):
            observed = fixture.spawn(argv, **kwargs)
            report = json.loads(observed["stdout"])
            for row in (report, *report["files"], *report["samples"]):
                row.update(debugPath=private_path, debugNumber=float("nan"))
            observed["stdout"] = json.dumps(report).encode()
            return observed

        document = fixture.run(spawn=spawn)
        self.assertEqual(document["cell_status"], "complete")
        self.assertEqual(document["provenance"]["before"], provenance())
        self.assertEqual(document["observations"][0]["raw_metrics"]["cpu_ns"], 120)
        for sample in document["samples"]:
            retained = sample["probe"]
            expected = fixture.report(sample["variant"], 2)
            for row, file in zip(expected["files"], fixture.corpus.files, strict=True):
                row["path"] = file.path
            self.assertEqual(retained, expected)
        stdout = io.StringIO()
        with (
            mock.patch.object(native, "collect", return_value=document),
            mock.patch("sys.stdout", stdout),
        ):
            result = native.main([
                "--probe", str(PROBE), "--source", str(ROOT),
                "--qualification", "/original.json", "--entity-qualification", "/entities.json",
                "--host-regime", "quiet", "--inner-rounds", "2",
            ])
        self.assertEqual(result, 0)
        self.assertNotIn(private_path, stdout.getvalue())
        self.assertNotIn("debugNumber", stdout.getvalue())
        self.assertNotIn("NaN", stdout.getvalue())
        self.assertEqual(json.loads(stdout.getvalue())["samples"], document["samples"])

    def test_invalid_receipt_containers_refuse_before_helpers_or_source_reads(self):
        original_raw, entity_raw = receipts()
        invalid_values = (None, True, 1, "invalid", {}, [None], [False], ["row"], [[]])
        for field in ("cases", "files"):
            for value in invalid_values:
                with self.subTest(field=field, value=value):
                    original, entity = json.loads(original_raw), json.loads(entity_raw)
                    (original if field == "cases" else entity)[field] = value
                    read_source = mock.Mock()
                    with mock.patch.object(native, "_receipt_contract") as helpers:
                        with self.assertRaises(native.CollectionError):
                            native.bind_qualifications(
                                json.dumps(original).encode(), json.dumps(entity).encode(),
                                native._sha256(PROBE_BYTES), read_source,
                            )
                    helpers.assert_not_called()
                    read_source.assert_not_called()
        for original, entity in (
            (None, json.loads(entity_raw)),
            ([], json.loads(entity_raw)),
            (json.loads(original_raw), None),
            (json.loads(original_raw), []),
        ):
            with self.assertRaises(native.CollectionError):
                native.bind_qualifications(
                    json.dumps(original).encode(), json.dumps(entity).encode(),
                    native._sha256(PROBE_BYTES), SOURCES.__getitem__,
                )
        for mutate in (
            lambda original, entity: original.update(authoredEntityComparison=None),
            lambda original, entity: original["authoredEntityComparison"].update(summary=[]),
            lambda original, entity: original.update(summary=None),
            lambda original, entity: original["cases"][0].update(authoredEntities=[]),
            lambda original, entity: entity.update(summary=None),
            lambda original, entity: entity["files"][0].update(entities=None),
            lambda original, entity: entity["files"][1].update(entities=[None]),
        ):
            original, entity = json.loads(original_raw), json.loads(entity_raw)
            mutate(original, entity)
            with mock.patch.object(native, "_receipt_contract") as helpers:
                with self.assertRaises(native.CollectionError):
                    native.bind_qualifications(
                        json.dumps(original).encode(), json.dumps(entity).encode(),
                        native._sha256(PROBE_BYTES), SOURCES.__getitem__,
                    )
            helpers.assert_not_called()

    def test_invalid_receipt_container_reaches_cli_refusal(self):
        original_raw, entity_raw = receipts()
        original = json.loads(original_raw)
        original["cases"] = [None]
        contents = {
            str(PROBE): PROBE_BYTES,
            "/original.json": json.dumps(original).encode(),
            "/entities.json": entity_raw,
        }
        stdout, stderr = io.StringIO(), io.StringIO()
        with (
            mock.patch.object(Path, "resolve", lambda path, **kwargs: path),
            mock.patch.object(Path, "read_bytes", lambda path: contents[str(path)]),
            mock.patch.object(native, "_receipt_contract") as helpers,
            mock.patch("sys.stdout", stdout),
            mock.patch("sys.stderr", stderr),
        ):
            result = native.main([
                "--probe", str(PROBE), "--source", str(ROOT),
                "--qualification", "/original.json", "--entity-qualification", "/entities.json",
                "--host-regime", "quiet", "--inner-rounds", "2",
            ])
        self.assertEqual(result, 1)
        self.assertEqual(stdout.getvalue(), "")
        self.assertIn("collection refused: original cases must be an array", stderr.getvalue())
        helpers.assert_not_called()

    def test_pressure_and_censored_rss_quarantine_whole_ordinals_without_retry(self):
        for failure in ("pressure", "rss", "rss-floor", "rows", "launch"):
            with self.subTest(failure=failure):
                fixture = Fixtures()
                def snapshot(regime, fixture=fixture, failure=failure):
                    observed = fixture.snapshot(regime)
                    if failure == "pressure" and fixture.pressure_calls == 5:
                        observed["cpu_busy_pct"] = 90
                    return observed
                def spawn(argv, fixture=fixture, failure=failure, **kwargs):
                    observed = fixture.spawn(argv, **kwargs)
                    if len(fixture.calls) == 3:
                        if failure == "rss":
                            observed["resources"]["peak_rss_bytes"] = None
                        elif failure == "rss-floor":
                            observed["resources"]["peak_rss_bytes"] = 50
                        elif failure == "rows":
                            report = json.loads(observed["stdout"])
                            report["files"][1]["entityChecksum"] = "wrong"
                            observed["stdout"] = json.dumps(report).encode()
                        elif failure == "launch":
                            raise OSError("injected launch failure")
                    return observed
                document = fixture.run(spawn=spawn, snapshot=snapshot)
                self.assertEqual(len(fixture.calls), 8)
                self.assertEqual(document["cell_status"], "inconclusive")
                self.assertEqual(document["invalid_samples"], 2)
                bad = [sample for sample in document["samples"] if sample["ordinal"] == 0]
                self.assertTrue(all(not sample["valid"] and sample["metrics"]["wall_ns"] is None for sample in bad))
                self.assertEqual(document["observations"][3]["raw_metrics"]["cpu_ns"], 120)
                if failure == "rss":
                    self.assertEqual(document["observations"][2]["peak_rss_floor_bytes"], 100)
                    self.assertIsNone(document["observations"][2]["raw_metrics"]["peak_rss_bytes"])

    def test_single_arm_work_and_native_identity_cannot_be_substituted(self):
        fixture = Fixtures()
        mutations = (
            lambda report: report.update(scope="native-parse-and-authored-entities-instrument"),
            lambda report: report.update(backend="swcNext"),
            lambda report: report.update(claimGrade=True),
            lambda report: report.update(preflightPasses=2),
            lambda report: report.update(warmupPasses=0),
            lambda report: report.update(timing="wrong timing boundaries"),
            lambda report: report["samples"].pop(),
            lambda report: report["samples"][0].update(parseNs=9),
            lambda report: report["files"][0].update(path="other.ts"),
            lambda report: report["files"][1].update(sourceChecksum="wrong"),
            lambda report: report["files"][1].update(entityCount=True),
            lambda report: report["files"][1].update(language="jsx"),
            lambda report: report["files"][1].update(sourceType="module"),
        )
        for mutate in mutations:
            report = fixture.report("oxc", 2)
            mutate(report)
            with self.assertRaises(native.CollectionError):
                native._verify_report(report, fixture.corpus, ROOT, "oxc", 2)

    def test_changed_executable_or_provenance_invalidates_the_cell(self):
        fixture = Fixtures()
        checks = 0
        def verify():
            nonlocal checks
            checks += 1
            if checks == 5:
                raise native.CollectionError("identity changed")
        document = fixture.run(verify=verify)
        self.assertEqual(len(fixture.calls), 2)
        self.assertEqual(document["cell_status"], "inconclusive")
        self.assertTrue(all(not sample["valid"] for sample in document["samples"]))
        fixture = Fixtures()
        captures = 0
        def host(root):
            nonlocal captures
            captures += 1
            observed = provenance()
            if captures == 2:
                observed["host"]["class_id"] = "changed"
            return observed
        document = fixture.run(host=host)
        self.assertEqual(document["invalid_samples"], 6)
        self.assertIn("host, collector or harness provenance changed", document["invalidation_reasons"])

    def test_unsupported_regimes_and_missing_host_facts_never_spawn(self):
        for settings in ({"host_regime": "uncontrolled"}, {"warmups": 0}, {"inner_rounds": 0}, {"timeout_seconds": float("nan")}):
            fixture = Fixtures()
            with self.assertRaises(native.CollectionError):
                fixture.run(**settings)
            self.assertEqual(fixture.calls, [])
        for mutate in (
            lambda value: value["host"].update(system="Windows"),
            lambda value: value["filesystem"].update(type="tmpfs"),
            lambda value: value["collectors"]["process_rusage"].update(supported=False),
            lambda value: value["harness_source"].update(clean=False),
        ):
            fixture = Fixtures()
            observed = provenance()
            mutate(observed)
            with self.assertRaises(native.CollectionError):
                fixture.run(host=lambda root: observed)
            self.assertEqual(fixture.calls, [])

    def test_extra_original_source_is_refused_without_any_process(self):
        original_raw, entity_raw = receipts()
        original, entities = Path("/original.json"), Path("/entities.json")
        contents = {str(PROBE): PROBE_BYTES, str(original): original_raw, str(entities): entity_raw,
            **{str(ROOT / path): raw for path, raw in SOURCES.items()}}
        with (
            mock.patch.object(Path, "resolve", lambda path, **kwargs: path),
            mock.patch.object(Path, "read_bytes", lambda path: contents[str(path)]),
            mock.patch.object(Path, "is_file", lambda path: True),
            mock.patch.object(native.os, "walk", return_value=[(str(ROOT), [], [*SOURCES, "extra.ts"])]),
            mock.patch.object(native, "run_collector", side_effect=lambda corpus, **kwargs: kwargs["verify_state"]()),
        ):
            with self.assertRaisesRegex(native.CollectionError, "full original qualification"):
                native.collect(probe=PROBE, source=ROOT, qualification=original,
                    entity_qualification=entities, host_regime="quiet", inner_rounds=1)


if __name__ == "__main__":
    unittest.main()

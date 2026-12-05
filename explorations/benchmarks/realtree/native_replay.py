"""Replay retained native component evidence without observing a host or executing tools.

Receipt bytes establish their recorded hash links, inventory and ordered entity rows.
The run retains source FNV checksums and output hashes, not their original payloads:
their consistency can be checked, but nonempty source bytes and historical stdout
cannot be reconstructed from SHA-256. An optional collector hook owns issuer and
on-disk verification. Neither this replay nor that hook promotes performance claims.
"""

from __future__ import annotations

import copy
import datetime
import hashlib
import json
import math
import re
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from typing import Any, Literal

from benchmarks.realtree import measure, native_build
from benchmarks.realtree import native_frontends as collector

TOP = {
    "schema", "claim_grade", "evidence_class", "cell_status", "started_utc", "duration_seconds",
    "workload", "conditions", "provenance", "samples", "observations", "statistics",
    "invalid_samples", "invalid_warmups", "invalidation_reasons",
}
WORKLOAD = {
    "language", "executable_sha256", "original_qualification_sha256",
    "entity_qualification_sha256", "source_manifest_sha256", "files",
}
FILE = {"path", "bytes", "sha256", "entities", "source_checksum", "entity_checksum"}
SAMPLE = {"job", "metrics", "ordinal", "probe", "host_pressure", "reasons", "valid", "variant", "warmup"}
OBSERVATION = {
    "variant", "ordinal", "warmup", "raw_metrics", "peak_rss_floor_bytes", "exit_code",
    "timed_out", "launch_error", "stdout_bytes", "stdout_sha256", "stderr_bytes", "stderr_sha256",
}
METRICS = {*measure._RESOURCE_FIELDS, "wall_ns", "cpu_ns", "blocked_ns"}
LOOP_CHANGE = "workload, executable, qualification or build receipt identity changed"
FINAL_CHANGE = "final " + LOOP_CHANGE
HOST_CHANGE = "host, collector or harness provenance changed"
GLOBAL_REASONS = {LOOP_CHANGE, FINAL_CHANGE, HOST_CHANGE}
RESOURCE_SCOPE = (
    "whole selected-frontend child: startup, source reads, preflight, warmup, samples, "
    "verification, serialization and exit; not per-parse CPU/RSS"
)
FIXED_CONDITIONS = {
    "campaign_stage": "exploratory", "host_regime": "quiet", "os_cache": "warm-steady",
    "schedule": "round-robin-by-ordinal-v1", "interleaved": True,
    "stopping_rule": "fixed-N-no-optional-stopping-v1",
    "confidence_interval": "paired-bootstrap-median-95-v1", "resource_scope": RESOURCE_SCOPE,
}
CONDITIONS = {*FIXED_CONDITIONS, "trials", "warmups", "inner_rounds", "native_passes_per_child",
    "scheduled_samples", "observed_samples", "host_acceptance"}


class ReplayError(ValueError):
    """Retained evidence does not satisfy the collector's observable contract."""


@dataclass(frozen=True)
class ReplayResult:
    cell_status: Literal["complete", "inconclusive"]
    statistics: dict[str, Any]
    source_manifest_sha256: str
    files: int
    entities: int
    build_binding: Literal["absent", "externally-pinned-at-start"]
    has_paired_wall_interval: bool
    collector_hook_checked: bool
    claim_grade: Literal[False] = False
    evidence_class: Literal["controlled-exploratory"] = "controlled-exploratory"
    limitations: tuple[str, ...] = (
        "Nonempty source bytes, source FNV values and historical stdout are not rederived from hashes.",
        "Host observations, historical identity interruptions and issuer authenticity need collector verification.",
        "Whole-child resource scope is unchanged; this is not a production release gate.",
    )


def _require(condition: bool, message: str) -> None:
    if not condition:
        raise ReplayError(message)


def _object(value: Any, fields: set[str] | None, label: str) -> dict[str, Any]:
    _require(isinstance(value, dict), f"{label} must be an object")
    if fields is not None:
        _require(set(value) == fields, f"{label} fields differ from the collector schema")
    return value


def _rows(value: Any, label: str) -> list[Any]:
    _require(isinstance(value, list), f"{label} must be an array")
    return value


def _integer(value: Any, minimum: int = 0) -> bool:
    return type(value) is int and value >= minimum


def _hash(value: Any, width: int = 64) -> bool:
    return isinstance(value, str) and re.fullmatch(f"[0-9a-f]{{{width}}}", value) is not None


def _encoded(value: Any) -> str:
    return json.dumps(value, allow_nan=False, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


def _same(left: Any, right: Any, message: str) -> None:
    _require(_encoded(left) == _encoded(right), message)


def _corpus(workload: Any, original_raw: bytes, entity_raw: bytes) -> collector.QualifiedCorpus:
    workload = _object(workload, WORKLOAD, "workload")
    for key in WORKLOAD - {"language", "files"}:
        _require(_hash(workload[key]), f"invalid workload {key}")
    _require(workload["language"] in collector.EXTENSIONS, "unsupported original language")
    _require(collector._sha256(original_raw) == workload["original_qualification_sha256"],
        "original qualification byte binding differs")
    _require(collector._sha256(entity_raw) == workload["entity_qualification_sha256"],
        "entity qualification byte binding differs")
    original = _object(json.loads(original_raw), None, "original qualification")
    entity = _object(json.loads(entity_raw), None, "entity qualification")
    cases = [_object(row, None, "original case") for row in _rows(original["cases"], "cases")]
    comparison = _object(original["authoredEntityComparison"], None, "original comparison")
    totals = _object(comparison["summary"], None, "original comparison summary")
    summary = _object(original["summary"], None, "original summary")
    _object(entity["summary"], None, "entity summary")
    for row in _rows(entity["files"], "entity files"):
        _object(row, None, "entity file")
        for record in _rows(row["entities"], "qualified entities"):
            _object(record, None, "qualified entity")
    for row in cases:
        facts = _object(row["authoredEntities"], None, "original authored entities")
        _require(row["complete"] is True and _integer(facts["nativeFacts"])
            and type(facts["matched"]) is int and facts["matched"] == facts["nativeFacts"]
            and facts["orderMismatch"] is False
            and all(facts[key] == [] for key in ("missing", "extra", "metadataDisagreements")),
            "original entity qualification is not exact")
    _require(type(original["schema"]) is int and original["schema"] == 1
        and original["language"] == workload["language"]
        and original["sourceManifestSha256"] == workload["source_manifest_sha256"]
        and original["candidate"] == {"protocol": "source-bytes-stdin",
            "executableSha256": workload["executable_sha256"]}
        and comparison["oracle"] == {"name": "typescript", "version": "5.9.3"}
        and type(summary["files"]) is int and summary["files"] == len(cases)
        and _integer(totals["exactCompleteFiles"], 1)
        and totals["exactCompleteFiles"] == len(cases)
        and type(totals["nativeFacts"]) is int
        and totals["nativeFacts"] == sum(row["authoredEntities"]["nativeFacts"] for row in cases),
        "original qualification identity differs")
    contract = collector._receipt_contract()
    files = contract.qualified_files(original)
    checksums = contract.qualified_entity_checksums(entity, original,
        workload["original_qualification_sha256"], workload["executable_sha256"], files)
    observed = _rows(workload["files"], "workload files")
    _require(len(observed) == len(files), "workload inventory is incomplete")
    manifest = hashlib.sha256()
    qualified = []
    for row, expected, checksum in zip(observed, files, checksums, strict=True):
        row = _object(row, FILE, "workload file")
        path, size, digest, count = expected
        _require(isinstance(path, str) and not PurePosixPath(path).is_absolute()
            and "\\" not in path and "\0" not in path
            and all(part not in {"", ".", ".."} for part in path.split("/"))
            and PurePosixPath(path).suffix in collector.EXTENSIONS[workload["language"]]
            and _integer(size) and _integer(count) and _hash(digest)
            and _hash(row["source_checksum"], 16), "invalid source inventory fields")
        _same([row[key] for key in ("path", "bytes", "sha256", "entities", "entity_checksum")],
            [path, size, digest, count, checksum], "source or ordered entity inventory differs")
        if size == 0:
            _require(digest == collector._sha256(b"")
                and row["source_checksum"] == contract.fnv1a64(b""), "empty source digest differs")
        manifest.update(f'{json.dumps(path, ensure_ascii=False)}\t{digest}\n'.encode())
        qualified.append(collector.QualifiedFile(path, size, digest, count, row["source_checksum"], checksum))
    _require(manifest.hexdigest() == workload["source_manifest_sha256"], "source manifest differs")
    return collector.QualifiedCorpus(workload["language"], workload["executable_sha256"],
        workload["original_qualification_sha256"], workload["entity_qualification_sha256"],
        workload["source_manifest_sha256"], tuple(qualified))


def _binding(value: Any, raw: bytes | None, corpus: collector.QualifiedCorpus) -> str:
    value = _object(value, None, "native build binding")
    if value.get("status") == "absent":
        _same(value, collector._build_provenance(None, None,
            executable_sha256=corpus.executable_sha256, executable_size_bytes=None),
            "absent build binding differs")
        _require(raw is None, "a later receipt cannot retroactively bind an unbound run")
        return "absent"
    _object(value, {"status", "receipt_sha256", "receipt"}, "native build binding")
    _require(value["status"] == "externally-pinned-at-start" and raw is not None,
        "the bound run requires its original build receipt bytes")
    retained = _object(value["receipt"], None, "build receipt")
    executable = _object(retained["executable"], None, "build executable")
    verified = native_build.verify(raw, receipt_sha256=value["receipt_sha256"], executable={
        "sha256": corpus.executable_sha256, "size_bytes": executable["size_bytes"],
    })
    _same(verified, retained, "retained build receipt differs from its pinned bytes")
    return value["status"]


def _native_failure(reason: str, corpus: collector.QualifiedCorpus) -> bool:
    return reason in {
        "not the selected symmetric single-frontend workload", "inconsistent native wall endpoints",
        "native timings must be JSON objects",
        "native workload identity, ordered rows or wall endpoints did not verify",
        *(f"native source or ordered-row digest differs: {file.path}" for file in corpus.files),
    }


def _intrinsic(sample: dict[str, Any], observation: dict[str, Any], corpus: collector.QualifiedCorpus,
    regime: measure.HostRegime, rounds: int) -> list[str]:
    pressure = _object(sample["host_pressure"], {"before", "after"}, "sample pressure")
    for value in pressure.values():
        _object(value, None, "pressure snapshot")
        _require(value.get("system") == regime.initial.get("system"), "sample host system differs")
    reasons = collector._sample_pressure_reasons(regime, pressure["before"], pressure["after"])
    _require(type(observation["timed_out"]) is bool, "timeout flag must be boolean")
    _require(observation["exit_code"] is None or type(observation["exit_code"]) is int,
        "exit code must be an integer or null")
    _require(observation["launch_error"] is None or isinstance(observation["launch_error"], str),
        "invalid launch error")
    if observation["timed_out"] or observation["exit_code"] != 0:
        reasons.append("child timed out or did not exit successfully")
    for stream in ("stdout", "stderr"):
        size, digest = observation[f"{stream}_bytes"], observation[f"{stream}_sha256"]
        _require(_integer(size) and _hash(digest), "invalid retained output identity")
        _require(size != 0 or digest == collector._sha256(b""), "empty output digest differs")
    if observation["stderr_bytes"]:
        reasons.append("child emitted unexpected stderr")
    native = _object(sample["probe"], None, "retained native report")
    if native:
        _require(observation["stdout_bytes"] > 0, "native report has no output payload")
        normalized = collector._verify_report(native, corpus, Path(), sample["variant"], rounds)
        _same(normalized, native, "retained native report is not the approved projection")
    else:
        failures = [value for value in sample["reasons"] if _native_failure(value, corpus)]
        _require(len(failures) == 1, "missing unique native refusal reason")
        reasons.extend(failures)
    raw = _object(observation["raw_metrics"], METRICS, "raw metrics")
    if collector._native_wall_exceeded(native, raw["wall_ns"]):
        reasons.append(collector.NATIVE_WALL_BOUND_REASON)
    _require(all(value is None or type(value) is int for value in raw.values()),
        "raw resource values must be integers or null")
    floor = observation["peak_rss_floor_bytes"]
    _require(floor is None or _integer(floor), "invalid inherited RSS floor")
    if observation["launch_error"] is not None:
        _require(observation["launch_error"].isidentifier()
            and observation["exit_code"] is None and observation["timed_out"] is False
            and observation["stdout_bytes"] == observation["stderr_bytes"] == 0
            and floor is None and all(value is None for value in raw.values()),
            "launch failure contradicts retained process observations")
    _require(all(raw[key] is None or _integer(raw[key])
        for key in set(measure._RESOURCE_FIELDS) - {"user_cpu_ns", "system_cpu_ns", "peak_rss_bytes"}),
        "raw process counters must be nonnegative or null")
    for key in ("wall_ns", "user_cpu_ns", "system_cpu_ns", "peak_rss_bytes"):
        value = raw[key]
        if value is None or value < 0 or (key in {"wall_ns", "peak_rss_bytes"} and value == 0):
            reasons.append("peak RSS is censored by the inherited harness high-water mark"
                if key == "peak_rss_bytes" and value is None and floor is not None
                else f"whole-child {key} is unavailable or invalid")
    if raw["peak_rss_bytes"] is not None and floor is not None and raw["peak_rss_bytes"] <= floor:
        reasons.append("peak RSS is censored by the inherited harness high-water mark")
    derived = {key: value for key, value in raw.items() if key not in {"cpu_ns", "blocked_ns"}}
    if all(_integer(raw[key]) for key in ("wall_ns", "user_cpu_ns", "system_cpu_ns")):
        measure.add_cpu_metrics(derived, wall_ns=raw["wall_ns"], parallel_cpu=False)
    else:
        derived.update(cpu_ns=None, blocked_ns=None)
    _same(derived, raw, "raw CPU or blocked-time arithmetic differs")
    return reasons


def replay(
    run: Mapping[str, Any], *, original_qualification_raw: bytes, entity_qualification_raw: bytes,
    build_receipt_raw: bytes | None = None,
    collector_replay_hook: Callable[[Mapping[str, Any]], None] | None = None,
) -> ReplayResult:
    """Check retained facts and replay arithmetic; do not infer unavailable source bytes."""
    try:
        document = json.loads(_encoded(run))
        return _replay(document, original_qualification_raw, entity_qualification_raw,
            build_receipt_raw, collector_replay_hook)
    except ReplayError:
        raise
    except (ValueError, TypeError, KeyError, AttributeError, collector.CollectionError) as error:
        raise ReplayError(f"invalid native component evidence: {error}") from error


def _replay(document: Any, original_raw: bytes, entity_raw: bytes, build_raw: bytes | None,
    hook: Callable[[Mapping[str, Any]], None] | None) -> ReplayResult:
    document = _object(document, TOP, "native run")
    _require(document["schema"] == collector.SCHEMA and document["claim_grade"] is False
        and document["evidence_class"] == "controlled-exploratory", "unsupported native run scope")
    datetime.datetime.strptime(document["started_utc"], "%Y-%m-%dT%H:%M:%SZ")
    duration = document["duration_seconds"]
    _require(type(duration) in {int, float} and math.isfinite(duration) and duration >= 0,
        "invalid run duration")
    corpus = _corpus(document["workload"], original_raw, entity_raw)
    conditions = _object(document["conditions"], CONDITIONS, "conditions")
    for key, value in FIXED_CONDITIONS.items():
        _same(conditions[key], value, f"unsupported {key}")
    _require(all(_integer(conditions[key], 1) for key in ("trials", "warmups", "inner_rounds")),
        "invalid fixed sample counts")
    _require(conditions["native_passes_per_child"] == conditions["inner_rounds"] + 2
        and type(conditions["native_passes_per_child"]) is int, "native pass count differs")
    provenance = _object(document["provenance"], {"before", "after", "native_build"}, "provenance")
    before = _object(provenance["before"], None, "initial provenance")
    for key in ("host", "filesystem", "collectors", "harness_source"):
        _object(before[key], None, f"initial {key}")
    _object(before["collectors"].get("process_rusage"), None, "process collector")
    if before["host"].get("system") == "Darwin":
        for key in ("power", "thermal"):
            _object(before["host"].get(key), None, f"initial {key}")
    collector._validate_provenance(before)
    after = _object(provenance["after"], None, "final provenance")
    binding = _binding(provenance["native_build"], build_raw, corpus)
    global_reasons = _rows(document["invalidation_reasons"], "global invalidation reasons")
    _require(all(isinstance(value, str) and value in GLOBAL_REASONS for value in global_reasons)
        and len(set(global_reasons)) == len(global_reasons), "unknown global invalidation")
    _require((_encoded(before) != _encoded(after)) == (HOST_CHANGE in global_reasons),
        "provenance change and invalidation disagree")
    acceptance = _object(conditions["host_acceptance"], {"initial", "final"}, "host acceptance")
    for snapshot in acceptance.values():
        _object(snapshot, None, "host acceptance snapshot")
        _require(snapshot.get("system") == before["host"]["system"], "host acceptance system differs")
    regime = measure.HostRegime("quiet", acceptance["initial"])
    initial = acceptance["initial"]
    pressure_key = "cpu_busy_pct" if measure._gates_on_cpu_busy(initial) else "load_1m_per_cpu"
    maximum = (measure.QUIET_MAX_CPU_BUSY_PCT if pressure_key == "cpu_busy_pct"
        else measure.QUIET_MAX_LOAD_PER_CPU)
    pressure = initial.get(pressure_key)
    _require(type(pressure) in {int, float} and math.isfinite(pressure) and 0 <= pressure <= maximum,
        "the initial host snapshot could not enter the quiet regime")
    variants = [measure.Variant(name, Path()) for name in collector.BACKENDS]
    job = measure.Job(collector.JOB, (), "", "")
    schedule = measure._interleave(variants, [job], conditions["trials"], conditions["warmups"])
    samples = _rows(document["samples"], "samples")
    observations = _rows(document["observations"], "observations")
    _require(len(samples) == len(observations) <= len(schedule), "sample/observation schedule differs")
    _same([conditions["scheduled_samples"], conditions["observed_samples"]],
        [len(schedule), len(samples)], "declared schedule counts differ")
    _require(len(samples) == len(schedule) or LOOP_CHANGE in global_reasons,
        "partial schedules require an explicit collector identity interruption")
    intrinsic = []
    for sample, observation, (variant, _, ordinal, warmup) in zip(
        samples, observations, schedule[:len(samples)], strict=True,
    ):
        _object(sample, SAMPLE, "sample")
        _object(observation, OBSERVATION, "observation")
        for value in (sample, observation):
            _require(type(value["ordinal"]) is int and type(value["warmup"]) is bool,
                "invalid sample identity types")
            _same([value[key] for key in ("variant", "ordinal", "warmup")],
                [variant.name, ordinal, warmup], "sample order or identity differs")
        _require(sample["job"] == collector.JOB and type(sample["valid"]) is bool,
            "sample job or validity differs")
        _require(all(isinstance(value, str) for value in _rows(sample["reasons"], "sample reasons")),
            "invalid sample reason")
        intrinsic.append(_intrinsic(sample, observation, corpus, regime, conditions["inner_rounds"]))
    bad = {sample["ordinal"] for sample, reasons in zip(samples, intrinsic, strict=True) if reasons}
    for sample, observation, reasons in zip(samples, observations, intrinsic, strict=True):
        valid = not global_reasons and sample["ordinal"] not in bad
        expected_reasons = list(reasons)
        expected_reasons.extend(value for value in global_reasons if value not in expected_reasons)
        if not valid and sample["ordinal"] in bad and not expected_reasons:
            expected_reasons.append("paired observation was quarantined")
        _same(sample["reasons"], expected_reasons, "sample invalidation reasons differ")
        _require(sample["valid"] is valid, "sample or pair quarantine differs")
        expected = observation["raw_metrics"] if valid else dict.fromkeys(METRICS)
        _same(sample["metrics"], expected, "retained metrics differ from raw or quarantined values")
    invalid = sum(not sample["valid"] and not sample["warmup"] for sample in samples)
    warmups = sum(not sample["valid"] and sample["warmup"] for sample in samples)
    _same([document["invalid_samples"], document["invalid_warmups"]], [invalid, warmups],
        "invalid sample counts differ")
    status = "inconclusive" if global_reasons or invalid or warmups else "complete"
    _require(document["cell_status"] == status, "collector cell status differs")
    statistics = measure.summarize({"samples": samples, "variants": dict.fromkeys(collector.BACKENDS),
        "variant_order": list(collector.BACKENDS), "jobs": {collector.JOB: {}}, "conditions": conditions})
    _same(document["statistics"], statistics, "saved statistics differ from replayed raw samples")
    if hook is not None:
        try:
            outcome = hook(copy.deepcopy(document))
        except Exception as error:
            raise ReplayError(f"collector replay hook failed: {error}") from error
        _require(outcome is None, "collector replay hook did not return success")
    wall = statistics[collector.JOB]["comparisons"]["swcNext_vs_oxc"]["metrics"]["wall_ns"]
    return ReplayResult(status, statistics, corpus.source_manifest_sha256, len(corpus.files),
        sum(file.entities for file in corpus.files), binding, bool(wall and wall["ci95_change_pct"]),
        hook is not None)

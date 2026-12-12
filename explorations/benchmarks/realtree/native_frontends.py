"""Collect qualified frontend processes with the existing FDU performance machinery.

This component-specific run is not a realtree engine run or a perf-record experiment.
Ledger adaptation must register its subject and whole-child resource scope rather than
inventing an engine-tree digest or treating parser timings as the public +3% gate.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import sys
import time
from collections.abc import Callable, Mapping
from contextlib import AbstractContextManager
from dataclasses import asdict, dataclass
from pathlib import Path, PurePosixPath
from types import SimpleNamespace
from typing import Any, Literal, TypedDict

from benchmarks.realtree import measure, native_build, provenance

SCHEMA: Literal["fdu-native-frontend-process-run-v1"] = "fdu-native-frontend-process-run-v1"
JOB = "native-authored-entity-process"
BACKENDS = ("oxc", "swcNext")
VERSIONS = {"oxc": "0.159.0", "swcNext": "0.7.0"}
# The pinned SingleReport metadata in parser_pair/projected.rs is part of the
# retained contract. Raw stdout may contain other fields; it is retained only by hash.
NATIVE_METADATA = {
    "qualification": (
        "not verified by this instrument; requires an independent exact full-original "
        "entity receipt for this executable"
    ),
    "options": (
        "fresh default arena per file, comments and parentheses retained, no tokens; "
        "decoded owned names, lexical owners and ordered original identifier spans"
    ),
    "timing": (
        "summed per-file wall endpoints; parse includes arena creation; parse-and-entities "
        "includes admission, projection and sorting before AST destruction; final endpoint "
        "includes the clock reads and AST/arena destruction but excludes owned-row "
        "destruction; exact row comparisons and serialization are outside all endpoints"
    ),
    "resources": (
        "CPU and peak RSS are not measured here; a collector's whole-child values include "
        "startup, source reads, selected-backend preflight, warmup and samples, exact row "
        "verification, serialization and exit; peak RSS includes preloaded sources and "
        "retained expected rows; these are not per-parse CPU or RSS"
    ),
}
NATIVE_TIMINGS = ("parseNs", "parseAndEntitiesNs", "parseAndEntitiesAndAstDropNs")
NATIVE_WALL_BOUND_REASON = "serial native timings exceed whole-child wall time"
EXTENSIONS = {
    "javascript": {".js", ".jsx", ".mjs", ".cjs"},
    "typescript": {".ts", ".tsx", ".mts", ".cts"},
}
FILESYSTEMS = {"apfs", "ext4", "xfs", "btrfs", "zfs"}
ENTITY_FIELDS = ("kind", "name", "start", "end", "owner")
ENTITY_PROJECTION = "js-ts-authored-entities-v1"


class CollectionError(measure.MeasureError):
    """The declared workload or controlled regime could not be established."""


@dataclass(frozen=True)
class QualifiedFile:
    path: str
    bytes: int
    sha256: str
    entities: int
    source_checksum: str
    entity_checksum: str


@dataclass(frozen=True)
class QualifiedCorpus:
    language: str
    executable_sha256: str
    original_qualification_sha256: str
    entity_qualification_sha256: str
    source_manifest_sha256: str
    files: tuple[QualifiedFile, ...]


class NativeProcessRun(TypedDict):
    schema: Literal["fdu-native-frontend-process-run-v1"]
    claim_grade: Literal[False]
    evidence_class: Literal["controlled-exploratory"]
    cell_status: Literal["complete", "inconclusive"]
    started_utc: str
    duration_seconds: float
    workload: dict[str, Any]
    conditions: dict[str, Any]
    provenance: dict[str, Any]
    samples: list[dict[str, Any]]
    observations: list[dict[str, Any]]
    statistics: dict[str, Any]
    invalid_samples: int
    invalid_warmups: int
    invalidation_reasons: list[str]


@dataclass(frozen=True)
class Observers:
    """Inject observations in tests without spawning or creating temporary files."""

    spawn: Callable[..., dict[str, Any]]
    pressure: Callable[[measure.HostRegime], dict[str, Any]]
    regime: Callable[[str, int], AbstractContextManager[measure.HostRegime]]
    provenance: Callable[[Path], dict[str, Any]]


def _sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def _build_provenance(
    raw: bytes | None,
    pinned_sha256: str | None,
    *,
    executable_sha256: str,
    executable_size_bytes: int | None,
) -> dict[str, Any]:
    if raw is None and pinned_sha256 is None:
        return {
            "status": "absent",
            "reason": "no externally pinned native build receipt was supplied",
            "receipt_sha256": None,
            "receipt": None,
        }
    if raw is None or pinned_sha256 is None:
        raise CollectionError("build receipt and its externally pinned SHA-256 are required together")
    if type(executable_size_bytes) is not int or executable_size_bytes < 1:
        raise CollectionError("build receipt binding requires the observed executable size")
    try:
        document = native_build.verify(
            raw,
            receipt_sha256=pinned_sha256,
            executable={"sha256": executable_sha256, "size_bytes": executable_size_bytes},
        )
    except (ValueError, KeyError, TypeError) as error:
        raise CollectionError(f"native build receipt did not verify: {error}") from error
    return {
        "status": "externally-pinned-at-start",
        "receipt_sha256": pinned_sha256,
        "receipt": document,
    }


def _qualified_files(receipt: Mapping[str, Any]) -> list[tuple[str, int, str, int]]:
    if "cases" in receipt:
        files = receipt["cases"]
        comparison = receipt["authoredEntityComparison"]["summary"]
        if comparison["exactCompleteFiles"] != len(files) or any(
            not row.get("authoredEntities")
            or any(
                row["authoredEntities"][field]
                for field in ("missing", "extra", "metadataDisagreements", "orderMismatch")
            )
            for row in files
        ):
            raise ValueError("the authored entity comparison is incomplete")
        paths = [row["source"] for row in files]
        counts = [row["authoredEntities"]["nativeFacts"] for row in files]
    else:
        if receipt["projection"] != "python-source-declarations-v1":
            raise ValueError("the Python benchmark requires the declaration receipt")
        files = receipt["files"]
        if receipt["summary"]["exact_files"] != len(files) or any(
            row["status"] != "exact" for row in files
        ):
            raise ValueError("the Python declaration comparison is incomplete")
        paths = [row["path"] for row in files]
        counts = [row["native_records"] for row in files]
    if not paths or len(set(paths)) != len(paths):
        raise ValueError("the corpus receipt requires unique source paths")
    return [
        (path, row["bytes"], row["sha256"], count)
        for path, row, count in zip(paths, files, counts, strict=True)
    ]


def _fnv1a64(data: bytes) -> str:
    result = 0xCBF29CE484222325
    for value in data:
        result = ((result ^ value) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{result:016x}"


def _qualified_entity_checksums(
    receipt: Mapping[str, Any],
    original: Mapping[str, Any],
    original_sha256: str,
    executable_sha256: str,
    files: list[tuple[str, int, str, int]],
) -> list[str]:
    if (
        type(receipt["schema"]) is not int
        or receipt["schema"] != 1
        or receipt["scope"] != "pinned-whole-file-entity-parity-only"
        or receipt["projection"] != ENTITY_PROJECTION
        or receipt["originalQualificationSha256"] != original_sha256
        or receipt["sourceManifestSha256"] != original["sourceManifestSha256"]
        or receipt["language"] != original["language"]
        or receipt["oracle"] != {"name": "typescript", "version": "5.9.3"}
        or receipt["candidate"] != {
            "executableSha256": executable_sha256,
            "oxc": "0.159.0",
            "swcNext": "0.7.0",
        }
    ):
        raise ValueError("entity qualification does not bind this original inventory and probe")
    expected_summary = {
        "files": len(files),
        "exactFiles": len(files),
        "disagreements": 0,
        "entities": sum(count for _, _, _, count in files),
        "zeroEntityFiles": sum(count == 0 for _, _, _, count in files),
    }
    summary = receipt["summary"]
    if (
        summary != expected_summary
        or any(type(value) is not int for value in summary.values())
        or len(receipt["files"]) != len(files)
    ):
        raise ValueError("the complete exact entity denominator is required")

    checksums = []
    for row, (path, size, digest, count) in zip(receipt["files"], files, strict=True):
        entities = row.get("entities")
        if (
            (row["source"], row["bytes"], row["sha256"]) != (path, size, digest)
            or row["expectedEntities"] != count
            or row["status"] != "exact"
            or not isinstance(entities, list)
            or len(entities) != count
        ):
            raise ValueError(f"missing exact qualified records for {path}")
        fields = []
        previous_end = 0
        for entity in entities:
            if (
                not isinstance(entity, dict)
                or set(entity) != set(ENTITY_FIELDS)
                or not isinstance(entity["kind"], str)
                or not isinstance(entity["name"], str)
                or type(entity["start"]) is not int
                or type(entity["end"]) is not int
                or not previous_end <= entity["start"] < entity["end"] <= size
            ):
                raise ValueError(f"invalid ordered entity ranges for {path}")
            previous_end = entity["end"]
            fields.append({key: entity[key] for key in ENTITY_FIELDS})
        starts = {row["start"] for row in fields}
        for entity in fields:
            owner = entity["owner"]
            if owner is not None and (
                type(owner) is not int or owner not in starts or owner == entity["start"]
            ):
                raise ValueError(f"invalid qualified entity owner for {path}")
        encoded = json.dumps({"entities": fields}, ensure_ascii=False, separators=(",", ":"))
        checksums.append(_fnv1a64(encoded.encode("utf-8")))
    return checksums


def _receipt_contract() -> SimpleNamespace:
    return SimpleNamespace(
        qualified_files=_qualified_files,
        qualified_entity_checksums=_qualified_entity_checksums,
        fnv1a64=_fnv1a64,
    )


def _receipt_object(value: Any, label: str) -> dict[str, Any]:
    if not isinstance(value, dict):
        raise CollectionError(f"{label} must be a JSON object")
    return value


def _receipt_records(value: Any, label: str) -> list[dict[str, Any]]:
    if not isinstance(value, list) or any(not isinstance(row, dict) for row in value):
        raise CollectionError(f"{label} must be an array of JSON objects")
    return value


def bind_qualifications(
    original_raw: bytes,
    entity_raw: bytes,
    executable_sha256: str,
    read_source: Callable[[str], bytes],
) -> QualifiedCorpus:
    """Bind both independent receipts to all original bytes and ordered entity rows."""
    try:
        original = _receipt_object(json.loads(original_raw), "original receipt")
        entity = _receipt_object(json.loads(entity_raw), "entity receipt")
        cases = _receipt_records(original.get("cases"), "original cases")
        entity_files = _receipt_records(entity.get("files"), "entity files")
        comparison = _receipt_object(
            original.get("authoredEntityComparison"), "original entity comparison"
        )
        _receipt_object(comparison.get("summary"), "original entity summary")
        _receipt_object(original.get("summary"), "original summary")
        _receipt_object(entity.get("summary"), "entity summary")
        for row in cases:
            _receipt_object(row.get("authoredEntities"), "original authored entities")
        for row in entity_files:
            _receipt_records(row.get("entities"), "qualified entity rows")
        contract = _receipt_contract()
        language = original["language"]
        files = contract.qualified_files(original)
        if (
            type(original["schema"]) is not int
            or original["schema"] != 1
            or language not in EXTENSIONS
            or original["candidate"] != {
                "protocol": "source-bytes-stdin",
                "executableSha256": executable_sha256,
            }
            or comparison["oracle"] != {"name": "typescript", "version": "5.9.3"}
            or type(original["summary"]["files"]) is not int
            or original["summary"]["files"] != len(files)
            or type(comparison["summary"]["nativeFacts"]) is not int
            or comparison["summary"]["nativeFacts"] != sum(row[3] for row in files)
            or any(
                row.get("complete") is not True
                or type(row["authoredEntities"]["matched"]) is not int
                or row["authoredEntities"]["matched"] != row["authoredEntities"]["nativeFacts"]
                or row["authoredEntities"]["orderMismatch"] is not False
                or any(
                    row["authoredEntities"][key] != []
                    for key in ("missing", "extra", "metadataDisagreements")
                )
                for row in original["cases"]
            )
        ):
            raise CollectionError("the exact original native qualification is required")
        manifest = hashlib.sha256()
        for path, size, digest, count in files:
            if (
                not isinstance(path, str)
                or "\\" in path
                or "\0" in path
                or any(part in {"", ".", ".."} for part in path.split("/"))
                or PurePosixPath(path).is_absolute()
                or PurePosixPath(path).suffix not in EXTENSIONS[language]
                or type(size) is not int
                or size < 0
                or type(count) is not int
                or count < 0
            ):
                raise CollectionError("invalid original file identity")
            manifest.update(f'{json.dumps(path, ensure_ascii=False)}\t{digest}\n'.encode())
        if manifest.hexdigest() != original["sourceManifestSha256"]:
            raise CollectionError("the original source inventory digest differs")
        entity_checksums = contract.qualified_entity_checksums(
            entity, original, _sha256(original_raw), executable_sha256, files
        )
        qualified = []
        for (path, size, digest, count), checksum in zip(files, entity_checksums, strict=True):
            raw = read_source(path)
            if len(raw) != size or _sha256(raw) != digest:
                raise CollectionError(f"qualified source changed: {path}")
            qualified.append(
                QualifiedFile(path, size, digest, count, contract.fnv1a64(raw), checksum)
            )
        return QualifiedCorpus(
            language,
            executable_sha256,
            _sha256(original_raw),
            _sha256(entity_raw),
            original["sourceManifestSha256"],
            tuple(qualified),
        )
    except (KeyError, TypeError, ValueError) as error:
        raise CollectionError(f"invalid qualification: {error}") from error


def _capture_provenance(root: Path) -> dict[str, Any]:
    host = provenance._host_facts()
    filesystem = provenance._filesystem_facts(root)
    if host["system"] == "Linux":
        filesystem["type"] = measure._linux_filesystem(root)
    host["filesystem"] = filesystem["type"]
    return {
        "host": host,
        "filesystem": filesystem,
        "collectors": provenance._collector_facts(),
        "harness_source": provenance._source_facts(provenance.PROJECT_ROOT),
        "native_cargo_lock_sha256": _sha256((provenance.PROJECT_ROOT / "Cargo.lock").read_bytes()),
        "collector_sources": {
            path.name: _sha256(path.read_bytes())
            for path in (
                Path(__file__), Path(measure.__file__), Path(native_build.__file__),
                Path(provenance.__file__),
            )
        },
    }


def _validate_provenance(document: Mapping[str, Any]) -> None:
    host = document.get("host", {})
    if (
        host.get("system") not in {"Darwin", "Linux"}
        or host.get("virtualization") not in {measure.BARE_METAL, measure.VIRTUALIZED}
        or any(
            not host.get(field)
            for field in ("arch", "class_id", "cpu_model", "cpu_count", "memory_bytes", "release")
        )
        or (document.get("filesystem") or {}).get("type") not in FILESYSTEMS
        or (document.get("collectors") or {}).get("process_rusage", {}).get("supported")
        is not True
        or (document.get("harness_source") or {}).get("clean") is not True
    ):
        raise CollectionError(
            "a supported filesystem, host, wait4 collector and clean harness are required"
        )
    if host["system"] == "Darwin" and (
        (host.get("power") or {}).get("source") != "AC"
        or (host.get("thermal") or {}).get("pressure") != "normal"
    ):
        raise CollectionError("quiet Darwin collection requires AC power and normal thermal pressure")


def _verify_report(
    report: dict[str, Any],
    corpus: QualifiedCorpus,
    root: Path,
    backend: str,
    inner_rounds: int,
) -> dict[str, Any]:
    if (
        not isinstance(report, dict)
        or not isinstance(report.get("files"), list)
        or not isinstance(report.get("samples"), list)
        or type(report["schema"]) is not int
        or report["schema"] != 1
        or report["scope"] != "native-single-backend-authored-entities-instrument"
        or report["projection"] != "js-ts-authored-entities-v1"
        or report["backend"] != backend
        or report["backendVersion"] != VERSIONS[backend]
        or report["claimGrade"] is not False
        or report["checksum"] != "fnv1a64"
        or type(report["preflightPasses"]) is not int
        or report["preflightPasses"] != 1
        or type(report["warmupPasses"]) is not int
        or report["warmupPasses"] != 1
        or len(report["samples"]) != inner_rounds
        or len(report["files"]) != len(corpus.files)
        or "pairs" in report
        or any(report.get(key) != value for key, value in NATIVE_METADATA.items())
    ):
        raise CollectionError("not the selected symmetric single-frontend workload")
    normalized = []
    for observed, expected in zip(report["files"], corpus.files, strict=True):
        suffix = PurePosixPath(expected.path).suffix
        language = (
            "jsx" if suffix in EXTENSIONS["javascript"]
            else "dts" if expected.path.endswith((".d.ts", ".d.mts", ".d.cts"))
            else "tsx" if suffix == ".tsx"
            else "ts"
        )
        source_type = (
            "module" if suffix in {".mjs", ".mts"}
            else "commonjs" if suffix in {".cjs", ".cts"}
            else "unambiguous"
        )
        if (
            not isinstance(observed, dict)
            or type(observed["bytes"]) is not int
            or type(observed["entityCount"]) is not int
            or observed["language"] != language
            or observed["sourceType"] != source_type
            or (
                observed["path"], observed["bytes"], observed["sourceChecksum"],
                observed["entityCount"], observed["entityChecksum"],
            )
            != (
                str(root / expected.path), expected.bytes, expected.source_checksum,
                expected.entities, expected.entity_checksum,
            )
        ):
            raise CollectionError(f"native source or ordered-row digest differs: {expected.path}")
        normalized.append({
            "path": expected.path,
            "bytes": expected.bytes,
            "sourceChecksum": expected.source_checksum,
            "language": language,
            "sourceType": source_type,
            "entityCount": expected.entities,
            "entityChecksum": expected.entity_checksum,
        })
    timings = []
    for sample in report["samples"]:
        if not isinstance(sample, dict):
            raise CollectionError("native timings must be JSON objects")
        values = [sample[key] for key in NATIVE_TIMINGS]
        if (
            any(type(value) is not int for value in values)
            or not 0 < values[0] <= values[1] <= values[2]
        ):
            raise CollectionError("inconsistent native wall endpoints")
        timings.append(dict(zip(NATIVE_TIMINGS, values, strict=True)))
    return {
        "schema": 1,
        "scope": "native-single-backend-authored-entities-instrument",
        "projection": "js-ts-authored-entities-v1",
        "backend": backend,
        "backendVersion": VERSIONS[backend],
        "claimGrade": False,
        **NATIVE_METADATA,
        "checksum": "fnv1a64",
        "preflightPasses": 1,
        "warmupPasses": 1,
        "files": normalized,
        "samples": timings,
    }


def _sample_pressure_reasons(
    regime: measure.HostRegime, before: Mapping[str, Any], after: Mapping[str, Any],
) -> list[str]:
    reasons = measure._host_pressure_reasons(regime, before, after)
    for boundary, snapshot in (("before", before), ("after", after)):
        cpu_occupancy = measure._gates_on_cpu_busy(snapshot)
        metric = "cpu_busy_pct" if cpu_occupancy else "load_1m_per_cpu"
        value = snapshot.get(metric)
        if value is not None and (
            type(value) not in {int, float}
            or not 0 <= value < math.inf
            or (cpu_occupancy and value > 100)
        ):
            reasons.append(f"quiet-host {metric} was out of range {boundary} the sample")
    return reasons


def _native_wall_exceeded(native: Mapping[str, Any], wall_ns: Any) -> bool:
    if not native or type(wall_ns) is not int or wall_ns <= 0:
        return False
    # The widest endpoint of every measured pass is serialized within the child
    # lifetime. Startup, verification and untimed passes only increase that lifetime.
    return sum(sample[NATIVE_TIMINGS[-1]] for sample in native["samples"]) > wall_ns


def run_collector(
    corpus: QualifiedCorpus,
    *,
    probe: Path,
    root: Path,
    verify_state: Callable[[], None],
    host_regime: str,
    trials: int = measure.DEFAULT_TRIALS,
    warmups: int = measure.DEFAULT_WARMUPS,
    inner_rounds: int,
    timeout_seconds: float = measure.DEFAULT_TIMEOUT_SECONDS,
    observers: Observers | None = None,
    build_receipt_raw: bytes | None = None,
    build_receipt_sha256: str | None = None,
    executable_size_bytes: int | None = None,
) -> NativeProcessRun:
    """Retain every observation; verify_state also checks any supplied receipt bytes."""
    if host_regime != "quiet":
        raise CollectionError("this collector supports only the quiet, warm-steady regime")
    if any(type(value) is not int or value < 1 for value in (trials, warmups, inner_rounds)):
        raise CollectionError("trials, warmups and inner rounds must be positive integers")
    if not math.isfinite(timeout_seconds) or timeout_seconds <= 0:
        raise CollectionError("timeout must be finite and positive")
    build_provenance = _build_provenance(
        build_receipt_raw, build_receipt_sha256,
        executable_sha256=corpus.executable_sha256,
        executable_size_bytes=executable_size_bytes,
    )
    observers = observers or Observers(
        measure._spawn,
        measure._host_pressure_snapshot,
        measure._host_regime,
        _capture_provenance,
    )
    started = time.time()
    clock = time.perf_counter()
    verify_state()
    before = observers.provenance(root)
    _validate_provenance(before)
    variants = [measure.Variant(name=name, path=probe, kind="native-frontend") for name in BACKENDS]
    job = measure.Job(
        JOB,
        (),
        "fresh child, warm-steady sources",
        "qualified authored entities",
        oracle="qualified-native-entities",
    )
    samples: list[measure.Sample] = []
    observations: list[dict[str, Any]] = []
    global_reasons: list[str] = []
    schedule = measure._interleave(variants, [job], trials, warmups)
    with observers.regime(host_regime, 0) as regime:
        for variant, _, ordinal, warmup in schedule:
            try:
                verify_state()
            except (CollectionError, OSError, ValueError):
                global_reasons.append(
                    "workload, executable, qualification or build receipt identity changed"
                )
                break
            pressure_before = observers.pressure(regime)
            selector = "oxc" if variant.name == "oxc" else "swc-next"
            try:
                outcome = observers.spawn(
                    [
                        str(probe), "--benchmark-entity-arm", selector, str(inner_rounds), "--",
                        *(str(root / file.path) for file in corpus.files),
                    ],
                    timeout_seconds=timeout_seconds,
                )
            except OSError as error:
                outcome = {
                    "timed_out": False,
                    "exit_code": None,
                    "wall_ns": None,
                    "resources": measure._resources_from_wait4(None),
                    "stdout": b"",
                    "stderr": "",
                    "launch_error": type(error).__name__,
                }
            pressure_after = observers.pressure(regime)
            reasons = _sample_pressure_reasons(regime, pressure_before, pressure_after)
            if outcome["timed_out"] or outcome["exit_code"] != 0:
                reasons.append("child timed out or did not exit successfully")
            if outcome["stderr"]:
                reasons.append("child emitted unexpected stderr")
            native = {}
            try:
                native = _verify_report(
                    json.loads(outcome["stdout"]), corpus, root, variant.name, inner_rounds
                )
            except CollectionError as error:
                reasons.append(str(error))
            except (KeyError, TypeError, ValueError):
                reasons.append(
                    "native workload identity, ordered rows or wall endpoints did not verify"
                )
            if _native_wall_exceeded(native, outcome["wall_ns"]):
                reasons.append(NATIVE_WALL_BOUND_REASON)
            metrics = {**outcome["resources"], "wall_ns": outcome["wall_ns"]}
            for key in ("wall_ns", "user_cpu_ns", "system_cpu_ns", "peak_rss_bytes"):
                value = metrics.get(key)
                if (
                    type(value) is not int
                    or value < 0
                    or (key in {"wall_ns", "peak_rss_bytes"} and value == 0)
                ):
                    if (
                        key == "peak_rss_bytes"
                        and value is None
                        and outcome.get("peak_rss_floor_bytes") is not None
                    ):
                        reasons.append(
                            "peak RSS is censored by the inherited harness high-water mark"
                        )
                    else:
                        reasons.append(f"whole-child {key} is unavailable or invalid")
            peak, floor = metrics.get("peak_rss_bytes"), outcome.get("peak_rss_floor_bytes")
            if type(peak) is int and type(floor) is int and peak <= floor:
                reasons.append("peak RSS is censored by the inherited harness high-water mark")
            if all(
                type(metrics.get(key)) is int and metrics[key] >= 0
                for key in ("wall_ns", "user_cpu_ns", "system_cpu_ns")
            ):
                measure.add_cpu_metrics(metrics, wall_ns=outcome["wall_ns"], parallel_cpu=False)
            else:
                metrics.update(cpu_ns=None, blocked_ns=None)
            samples.append(
                measure.Sample(
                    variant.name, JOB, ordinal, warmup, not reasons, reasons, dict(metrics),
                    probe=native,
                    host_pressure={"before": pressure_before, "after": pressure_after},
                )
            )
            observations.append(
                {
                    "variant": variant.name,
                    "ordinal": ordinal,
                    "warmup": warmup,
                    "raw_metrics": metrics,
                    "peak_rss_floor_bytes": outcome.get("peak_rss_floor_bytes"),
                    "exit_code": outcome["exit_code"],
                    "timed_out": outcome["timed_out"],
                    "launch_error": outcome.get("launch_error"),
                    "stdout_bytes": len(outcome["stdout"]),
                    "stdout_sha256": _sha256(outcome["stdout"]),
                    "stderr_bytes": len(outcome["stderr"].encode()),
                    "stderr_sha256": _sha256(outcome["stderr"].encode()),
                }
            )
            try:
                verify_state()
            except (CollectionError, OSError, ValueError):
                global_reasons.append(
                    "workload, executable, qualification or build receipt identity changed"
                )
                break
        final_pressure = observers.pressure(regime)
    try:
        after = observers.provenance(root)
    except (OSError, measure.MeasureError, provenance.ProvenanceError) as error:
        after = {"unavailable": type(error).__name__}
    if after != before:
        global_reasons.append("host, collector or harness provenance changed")
    try:
        verify_state()
    except (CollectionError, OSError, ValueError):
        global_reasons.append(
            "final workload, executable, qualification or build receipt identity changed"
        )
    bad_ordinals = {sample.ordinal for sample in samples if not sample.valid}
    for sample in samples:
        if global_reasons or sample.ordinal in bad_ordinals:
            sample.valid = False
            sample.reasons.extend(
                reason for reason in global_reasons if reason not in sample.reasons
            )
            if sample.ordinal in bad_ordinals and not sample.reasons:
                sample.reasons.append("paired observation was quarantined")
            sample.metrics = {key: None for key in sample.metrics}
    serialized = [sample.as_json() for sample in samples]
    invalid_samples = sum(not sample.valid and not sample.warmup for sample in samples)
    invalid_warmups = sum(not sample.valid and sample.warmup for sample in samples)
    conditions = {
        "trials": trials,
        "warmups": warmups,
        "inner_rounds": inner_rounds,
        "campaign_stage": "exploratory",
        "host_regime": host_regime,
        "os_cache": "warm-steady",
        "schedule": "round-robin-by-ordinal-v1",
        "interleaved": True,
        "stopping_rule": "fixed-N-no-optional-stopping-v1",
        "confidence_interval": "paired-bootstrap-median-95-v1",
        "host_acceptance": {"initial": regime.initial, "final": final_pressure},
        "resource_scope": (
            "whole selected-frontend child: startup, source reads, preflight, warmup, samples, "
            "verification, serialization and exit; not per-parse CPU/RSS"
        ),
        "native_passes_per_child": inner_rounds + 2,
        "scheduled_samples": len(schedule),
        "observed_samples": len(samples),
    }
    statistics = measure.summarize(
        {
            "samples": serialized,
            "variants": dict.fromkeys(BACKENDS),
            "variant_order": list(BACKENDS),
            "jobs": {JOB: {}},
            "conditions": conditions,
        }
    )
    return {
        "schema": SCHEMA,
        "claim_grade": False,
        "evidence_class": "controlled-exploratory",
        "cell_status": (
            "inconclusive" if global_reasons or invalid_samples or invalid_warmups else "complete"
        ),
        "started_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(started)),
        "duration_seconds": round(time.perf_counter() - clock, 3),
        "workload": asdict(corpus),
        "conditions": conditions,
        "provenance": {"before": before, "after": after, "native_build": build_provenance},
        "samples": serialized,
        "observations": observations,
        "statistics": statistics,
        "invalid_samples": invalid_samples,
        "invalid_warmups": invalid_warmups,
        "invalidation_reasons": global_reasons,
    }


def collect(
    *,
    probe: Path,
    source: Path,
    qualification: Path,
    entity_qualification: Path,
    host_regime: str,
    inner_rounds: int,
    trials: int = measure.DEFAULT_TRIALS,
    warmups: int = measure.DEFAULT_WARMUPS,
    timeout_seconds: float = measure.DEFAULT_TIMEOUT_SECONDS,
    build_receipt: Path | None = None,
    build_receipt_sha256: str | None = None,
) -> NativeProcessRun:
    """Verify all on-disk identities before and after each measured child."""
    if (build_receipt is None) != (build_receipt_sha256 is None):
        raise CollectionError("build receipt and its externally pinned SHA-256 are required together")
    if sys.platform != "darwin" and not sys.platform.startswith("linux"):
        raise CollectionError("single-frontend process collection supports Darwin and Linux only")
    root, probe = source.resolve(strict=True), probe.resolve(strict=True)
    original_raw, entity_raw = qualification.read_bytes(), entity_qualification.read_bytes()
    probe_raw = probe.read_bytes()
    probe_sha256, probe_size = _sha256(probe_raw), len(probe_raw)
    # Keep the executable's identity, not a second live payload during later rechecks.
    del probe_raw
    build_raw = None if build_receipt is None else build_receipt.read_bytes()

    def read_source(name: str) -> bytes:
        path = root / name
        if path.resolve(strict=True) != path or not path.is_file():
            raise CollectionError(f"source is not an original regular file: {name}")
        return path.read_bytes()

    corpus = bind_qualifications(original_raw, entity_raw, probe_sha256, read_source)

    def verify_state() -> None:
        if (
            _sha256(probe.read_bytes()) != corpus.executable_sha256
            or qualification.read_bytes() != original_raw
            or entity_qualification.read_bytes() != entity_raw
            or (build_receipt is not None and build_receipt.read_bytes() != build_raw)
        ):
            raise CollectionError("executable, qualification or build receipt changed")
        actual = set()

        def unreadable(error: OSError) -> None:
            raise CollectionError("source inventory could not be read") from error

        for directory, _, names in os.walk(root, followlinks=False, onerror=unreadable):
            for name in names:
                path = Path(directory) / name
                if path.suffix in EXTENSIONS[corpus.language]:
                    actual.add(path.relative_to(root).as_posix())
        if actual != {file.path for file in corpus.files}:
            raise CollectionError("source inventory differs from the full original qualification")
        for file in corpus.files:
            raw = read_source(file.path)
            if len(raw) != file.bytes or _sha256(raw) != file.sha256:
                raise CollectionError(f"qualified source changed: {file.path}")

    return run_collector(
        corpus,
        probe=probe,
        root=root,
        verify_state=verify_state,
        host_regime=host_regime,
        trials=trials,
        warmups=warmups,
        inner_rounds=inner_rounds,
        timeout_seconds=timeout_seconds,
        build_receipt_raw=build_raw,
        build_receipt_sha256=build_receipt_sha256,
        executable_size_bytes=probe_size,
    )


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("probe", "source", "qualification", "entity-qualification"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument(
        "--build-receipt", type=Path,
        help="optional unsigned native build receipt; requires --build-receipt-sha256",
    )
    parser.add_argument(
        "--build-receipt-sha256",
        help="externally pinned SHA-256 of the exact receipt bytes; requires --build-receipt",
    )
    parser.add_argument("--host-regime", choices=("quiet",), required=True)
    parser.add_argument("--inner-rounds", type=int, required=True)
    parser.add_argument("--trials", type=int, default=measure.DEFAULT_TRIALS)
    parser.add_argument("--warmups", type=int, default=measure.DEFAULT_WARMUPS)
    parser.add_argument("--timeout-seconds", type=float, default=measure.DEFAULT_TIMEOUT_SECONDS)
    arguments = parser.parse_args(argv)
    try:
        document = collect(**vars(arguments))
        print(json.dumps(document, ensure_ascii=False, allow_nan=False))
        return 0 if document["cell_status"] == "complete" else 3
    except (measure.MeasureError, OSError, ValueError) as error:
        print(f"native frontend collection refused: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))

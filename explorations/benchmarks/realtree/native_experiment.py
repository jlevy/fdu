"""Typed native component artifacts derived from the same run their replay checked.

The caller supplies ReplayResult from native_replay.replay for these exact evidence
payloads. This builder checks their byte references and measured projections; it does
not authenticate a caller-created replay result, reobserve files, or repeat issuer
verification. The standard loader owns that replay boundary when reading an artifact.
"""

from __future__ import annotations

import gzip
import hashlib
import json
from collections.abc import Mapping, Sequence
from pathlib import Path, PurePosixPath
from statistics import median
from typing import Any, Literal

from pydantic import ConfigDict, Field, model_validator

from benchmarks.realtree import measure, native_replay
from benchmarks.realtree import native_frontends as collector
from benchmarks.realtree.experiment import Complexity, Strict

CONTRACT = "fdu.performance:NativeComponentExperiment/v1"
SCHEMA_NAME = "native-component-experiment.schema.yaml"
METRICS = ("wall_ns", "cpu_ns", "user_cpu_ns", "system_cpu_ns", "blocked_ns", "peak_rss_bytes")
Decision = Literal["baseline", "rejected", "in-progress", "blocked", "superseded"]
PrimaryMetric = Literal["wall_ns", "cpu_ns", "user_cpu_ns", "system_cpu_ns", "blocked_ns", "peak_rss_bytes"]
STAGE_ENDPOINTS = {
    "parse": "parseNs",
    "parse_and_entities": "parseAndEntitiesNs",
    "through_ast_drop": "parseAndEntitiesAndAstDropNs",
}
STAGE_LABELS = {
    "parse": "Parse",
    "parse_and_entities": "Parse + exact projection",
    "through_ast_drop": "Through AST drop",
}
STAGE_RESOURCE_SCOPE = (
    "CPU, RSS, source reads, row verification and serialization have no per-stage observations"
)


class NativeStrict(Strict):
    model_config = ConfigDict(extra="forbid", strict=True, allow_inf_nan=False)


class EvidenceReference(NativeStrict):
    path: str
    sha256: str = Field(pattern=r"^[0-9a-f]{64}$", description="SHA-256 of exact archived bytes.")
    payload_sha256: str = Field(pattern=r"^[0-9a-f]{64}$", description="SHA-256 after optional gzip decoding.")
    encoding: Literal["json", "gzip-json"]

    @model_validator(mode="after")
    def _portable_reference(self) -> EvidenceReference:
        path = self.path
        if (not path or PurePosixPath(path).is_absolute() or "\\" in path or "\0" in path
            or any(part in {"", ".", ".."} for part in path.split("/"))
            or ":" in path or any(ord(char) < 32 for char in path)):
            raise ValueError("evidence paths must be portable repository-relative paths")
        if self.encoding == "gzip-json":
            if not path.endswith(".json.gz"):
                raise ValueError("gzip evidence must end in .json.gz")
        elif not path.endswith(".json") or self.sha256 != self.payload_sha256:
            raise ValueError("plain JSON evidence must bind its identical payload bytes")
        return self


class Host(NativeStrict):
    system: Literal["Darwin", "Linux"]
    release: str = Field(min_length=1)
    arch: str = Field(min_length=1)
    cpu_model: str = Field(min_length=1)
    cpu_count: int = Field(ge=1)
    memory_bytes: int = Field(ge=1)
    class_id: str = Field(min_length=1)
    virtualization: Literal["bare-metal", "virtualized"]
    performance_cores: int | None = Field(default=None, ge=0)
    efficiency_cores: int | None = Field(default=None, ge=0)
    filesystem: str = Field(min_length=1)
    solid_state: bool | None = None
    power_source: str | None = None
    thermal_pressure: str | None = None


class Subject(NativeStrict):
    language: Literal["javascript", "typescript"]
    projection: Literal["js-ts-authored-entities-v1"]
    source_manifest_sha256: str = Field(pattern=r"^[0-9a-f]{64}$")
    files: int = Field(ge=1)
    source_bytes: int = Field(ge=0)
    entities: int = Field(ge=0)
    zero_entity_files: int = Field(ge=0)
    corpus_provenance: str = Field(min_length=1)
    corpus_reconstructible: bool
    host: Host

    @model_validator(mode="after")
    def _denominator(self) -> Subject:
        if (not self.corpus_provenance.strip() or self.zero_entity_files > self.files
            or self.entities < self.files - self.zero_entity_files
            or (self.entities == 0) != (self.zero_entity_files == self.files)):
            raise ValueError("invalid original corpus provenance or denominators")
        return self


class ParserIdentity(NativeStrict):
    name: Literal["oxc", "swcNext"]
    version: Literal["0.159.0", "0.7.0"]


class CargoProfile(NativeStrict):
    opt_level: Literal["0", "1", "2", "3", "s", "z"]
    debuginfo: int | Literal["line-directives-only", "line-tables-only"] | None
    debug_assertions: bool
    overflow_checks: bool
    test: Literal[False]

    @model_validator(mode="before")
    @classmethod
    def _actual_test_flag(cls, value: Any) -> Any:
        if isinstance(value, Mapping) and value.get("test") is not False:
            raise ValueError("Cargo test profile must be false")
        return value

    @model_validator(mode="after")
    def _debug_level(self) -> CargoProfile:
        if type(self.debuginfo) is int and not 0 <= self.debuginfo <= 2:
            raise ValueError("Cargo numeric debuginfo must be between zero and two")
        return self


class Build(NativeStrict):
    manifest_id: str = Field(pattern=r"^[0-9a-f]{64}$")
    source_revision: str = Field(pattern=r"^[0-9a-f]{40}$")
    source_tree: str = Field(pattern=r"^[0-9a-f]{40}$")
    native_tree: str = Field(pattern=r"^[0-9a-f]{40}$")
    native_lock_sha256: str = Field(pattern=r"^[0-9a-f]{64}$")
    target: str = Field(min_length=1)
    requested_profile: Literal["release"]
    reported_profile: CargoProfile
    features: list[str]
    rustc: str = Field(description="Observed PATH rustc version; compiler overrides remain unattested.")
    cargo: str = Field(description="Observed PATH Cargo version.")


class Method(NativeStrict):
    control: str = Field(min_length=1)
    candidate: str = Field(min_length=1)
    control_parser: ParserIdentity
    candidate_parser: ParserIdentity
    executable_sha256: str = Field(pattern=r"^[0-9a-f]{64}$")
    executable_size_bytes: int | None = Field(ge=1)
    build_binding: Literal["absent", "externally-pinned-at-start"]
    build: Build | None
    trials: int = Field(ge=1)
    warmups: int = Field(ge=1)
    inner_rounds: int = Field(ge=1)
    native_passes_per_child: int = Field(ge=3)
    interleaved: Literal[True]
    schedule: Literal["round-robin-by-ordinal-v1"]
    host_regime: Literal["quiet"]
    os_cache: Literal["warm-steady"]
    stopping_rule: Literal["fixed-N-no-optional-stopping-v1"]
    confidence_interval: Literal["paired-bootstrap-median-95-v1"]
    resource_scope: str

    @model_validator(mode="before")
    @classmethod
    def _actual_interleaving(cls, value: Any) -> Any:
        if isinstance(value, Mapping) and value.get("interleaved") is not True:
            raise ValueError("the native process schedule must be interleaved")
        return value

    @model_validator(mode="after")
    def _fixed_work(self) -> Method:
        if (self.control_parser.model_dump() != {"name": "oxc", "version": "0.159.0"}
            or self.candidate_parser.model_dump() != {"name": "swcNext", "version": "0.7.0"}
            or self.native_passes_per_child != self.inner_rounds + 2
            or self.resource_scope != native_replay.RESOURCE_SCOPE
            or not self.control.strip() or not self.candidate.strip()):
            raise ValueError("native method differs from the qualified symmetric work")
        bound = self.build_binding == "externally-pinned-at-start"
        if bound != (self.build is not None) or bound != (self.executable_size_bytes is not None):
            raise ValueError("build metadata and executable size require the recorded build binding")
        return self


class Bindings(NativeStrict):
    workload_sha256: str = Field(pattern=r"^[0-9a-f]{64}$", description="Canonical JSON digest of the full raw workload, including per-file rows.")
    run_schema: Literal["fdu-native-frontend-process-run-v1"]
    run: EvidenceReference
    original_qualification: EvidenceReference
    entity_qualification: EvidenceReference
    build_receipt: EvidenceReference | None
    collector_hook_checked: bool
    limitations: list[str]

    @model_validator(mode="after")
    def _unique_evidence(self) -> Bindings:
        paths = [self.run.path, self.original_qualification.path, self.entity_qualification.path]
        if self.build_receipt is not None:
            paths.append(self.build_receipt.path)
        if len(paths) != len(set(paths)) or not self.limitations:
            raise ValueError("named evidence paths must be distinct and replay limitations retained")
        return self


class Metric(NativeStrict):
    control_median: float | None = Field(ge=0)
    candidate_median: float | None = Field(ge=0)
    control_samples: int = Field(ge=0)
    candidate_samples: int = Field(ge=0)
    pairs: int = Field(ge=0)
    change_pct: float | None
    ci95_low_pct: float | None
    ci95_high_pct: float | None
    control_p95_over_median: float | None = Field(ge=0)
    candidate_p95_over_median: float | None = Field(ge=0)
    direction: Literal["improved", "regressed", "unclear", "unknown"]

    @model_validator(mode="after")
    def _nullable_evidence(self) -> Metric:
        if (self.pairs > min(self.control_samples, self.candidate_samples)
            or (self.control_median is None) != (self.control_samples == 0)
            or (self.candidate_median is None) != (self.candidate_samples == 0)
            or (self.control_median is None and self.control_p95_over_median is not None)
            or (self.candidate_median is None and self.candidate_p95_over_median is not None)):
            raise ValueError("metric denominators disagree with the observed arms")
        low, high = self.ci95_low_pct, self.ci95_high_pct
        if ((low is None) != (high is None) or (low is not None and low > high)
            or (self.pairs < 3 and (self.change_pct is not None or low is not None))
            or (self.change_pct is None) != (low is None)):
            raise ValueError("paired changes and intervals require sufficient nonzero-control pairs")
        if self.direction != measure._direction(low, high):
            raise ValueError("metric direction disagrees with its interval")
        return self


class Throughput(NativeStrict):
    """Medians of each child's exact bytes / serial stage wall, in MiB/s."""

    control_median: float | None = Field(ge=0)
    candidate_median: float | None = Field(ge=0)
    control_samples: int = Field(ge=0)
    candidate_samples: int = Field(ge=0)


class Stage(NativeStrict):
    endpoint: Literal["parseNs", "parseAndEntitiesNs", "parseAndEntitiesAndAstDropNs"]
    wall_ns: Metric
    throughput_mib_s: Throughput

    @model_validator(mode="after")
    def _same_samples(self) -> Stage:
        for arm in ("control", "candidate"):
            count = getattr(self.wall_ns, f"{arm}_samples")
            rate = getattr(self.throughput_mib_s, f"{arm}_median")
            if (getattr(self.throughput_mib_s, f"{arm}_samples") != count
                or (rate is None) != (count == 0)):
                raise ValueError("stage wall and throughput must describe the same children")
        return self


class StageEvidence(NativeStrict):
    aggregation: Literal["serial-total-per-child-v1"]
    sample_unit: Literal["valid-nonwarmup-child-ordinal-v1"]
    inner_rounds: int = Field(ge=1)
    source_manifest_sha256: str = Field(pattern=r"^[0-9a-f]{64}$")
    source_bytes_per_round: int = Field(ge=0)
    source_bytes_per_child: int = Field(ge=0)
    wall_scope: str
    resource_scope: str
    cell_status: Literal["complete", "inconclusive"]
    stages: dict[str, Stage]

    @model_validator(mode="after")
    def _fixed_scope(self) -> StageEvidence:
        if (set(self.stages) != set(STAGE_ENDPOINTS)
            or any(self.stages[name].endpoint != endpoint for name, endpoint in STAGE_ENDPOINTS.items())
            or self.source_bytes_per_child != self.source_bytes_per_round * self.inner_rounds
            or self.wall_scope != collector.NATIVE_METADATA["timing"]
            or self.resource_scope != STAGE_RESOURCE_SCOPE):
            raise ValueError("stage endpoints, scope or byte normalization differ from the native work")
        return self


class JobResult(NativeStrict):
    job: Literal["native-authored-entity-process"]
    cell_status: Literal["complete", "inconclusive"]
    quarantine: Literal["none", "invalid-pairs", "whole-cell"]
    invalid_samples: int = Field(ge=0)
    invalid_warmups: int = Field(ge=0)
    scheduled_samples: int = Field(ge=1)
    observed_samples: int = Field(ge=0)
    invalidation_reasons: list[str]
    sample_reasons: list[str]
    metrics: dict[str, Metric]

    @model_validator(mode="after")
    def _quarantine_status(self) -> JobResult:
        invalid = self.invalid_samples + self.invalid_warmups
        expected = "whole-cell" if self.invalidation_reasons else "invalid-pairs" if invalid else "none"
        status = "complete" if expected == "none" else "inconclusive"
        if (set(self.metrics) != set(METRICS) or invalid > self.observed_samples
            or self.observed_samples > self.scheduled_samples
            or self.cell_status != status or self.quarantine != expected
            or (expected == "whole-cell" and invalid != self.observed_samples)
            or any(reason not in native_replay.GLOBAL_REASONS for reason in self.invalidation_reasons)
            or len(set(self.invalidation_reasons)) != len(self.invalidation_reasons)
            or self.sample_reasons != sorted(set(self.sample_reasons))
            or (invalid and not self.sample_reasons)
            or (expected == "none" and self.sample_reasons)
            or (self.observed_samples < self.scheduled_samples and native_replay.LOOP_CHANGE not in self.invalidation_reasons)):
            raise ValueError("native result status, quarantine or schedule is inconsistent")
        return self


class Verdict(NativeStrict):
    decision: Decision
    primary_job: Literal["native-authored-entity-process"]
    primary_metric: PrimaryMetric
    change_pct: float | None
    reason: str = Field(min_length=1)
    kept: Literal["neither"]
    commit: str | None = Field(default=None, description="Assessment reference; it does not identify a shipped arm.")


class NativeComponentExperiment(NativeStrict):
    kind: Literal["native-component"]
    id: str = Field(pattern=r"^exp-\d{3}$")
    title: str = Field(min_length=1)
    date: str = Field(pattern=r"^\d{4}-\d{2}-\d{2}$")
    hypotheses: list[str]
    phase: Literal["controlled-exploratory"]
    claim_grade: Literal[False]
    subject: Subject
    method: Method
    bindings: Bindings
    results: list[JobResult]
    stage_evidence: StageEvidence | None = Field(
        default=None, description="Replayed cumulative wall endpoints; absent on older compact records."
    )
    complexity: Complexity
    verdict: Verdict

    @model_validator(mode="before")
    @classmethod
    def _no_promotion(cls, value: Any) -> Any:
        if isinstance(value, Mapping) and value.get("claim_grade") is not False:
            raise ValueError("native component artifacts remain non-claim-grade")
        return value

    @model_validator(mode="after")
    def _bound_assessment(self) -> NativeComponentExperiment:
        if len(self.results) != 1:
            raise ValueError("this contract records exactly one native component job")
        result = self.results[0]
        if (result.scheduled_samples != 2 * (self.method.trials + self.method.warmups)
            or result.invalid_samples > 2 * self.method.trials
            or result.invalid_warmups > 2 * self.method.warmups
            or (self.bindings.build_receipt is not None) != (self.method.build is not None)):
            raise ValueError("artifact schedule or build evidence does not bind its method")
        metric = result.metrics[self.verdict.primary_metric]
        if any(max(value.control_samples, value.candidate_samples, value.pairs) > self.method.trials
            for value in result.metrics.values()):
            raise ValueError("metric samples cannot exceed the fixed trial count")
        stages = self.stage_evidence
        if stages is not None:
            if (stages.source_manifest_sha256 != self.subject.source_manifest_sha256
                or stages.source_bytes_per_round != self.subject.source_bytes
                or stages.inner_rounds != self.method.inner_rounds
                or stages.cell_status != result.cell_status):
                raise ValueError("stage evidence must bind the same corpus, rounds and cell status")
            wall = result.metrics["wall_ns"]
            for stage in stages.stages.values():
                if ((stage.wall_ns.control_samples, stage.wall_ns.candidate_samples, stage.wall_ns.pairs)
                    != (wall.control_samples, wall.candidate_samples, wall.pairs)):
                    raise ValueError("stage evidence must retain the same valid child ordinals")
        expected = metric.change_pct if result.cell_status == "complete" else None
        if self.verdict.change_pct != expected:
            raise ValueError("verdict headline must match its complete-cell paired metric or remain null")
        if not self.title.strip() or not self.verdict.reason.strip():
            raise ValueError("title and assessment reason may not be blank")
        return self


def _sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def evidence_payload(path: str, raw: bytes) -> bytes:
    try:
        return gzip.decompress(raw) if path.endswith(".json.gz") else raw
    except (OSError, EOFError) as error:
        raise ValueError("archived gzip evidence is invalid or incomplete") from error


def evidence_reference(path: str, raw: bytes) -> dict[str, Any]:
    payload = evidence_payload(path, raw)
    return EvidenceReference(path=path, sha256=_sha256(raw), payload_sha256=_sha256(payload),
        encoding="gzip-json" if path.endswith(".json.gz") else "json").model_dump(mode="json")


def _same(left: Any, right: Any, label: str) -> None:
    if native_replay._encoded(left) != native_replay._encoded(right):
        raise ValueError(f"{label} differs from the supplied replay")


def _compact_metric(statistics: Mapping[str, Any], samples: Sequence[measure.Sample], name: str) -> dict[str, Any]:
    arms = [statistics["variants"][arm]["metrics"][name] for arm in collector.BACKENDS]
    absolute_pairs = measure._pairs(samples, collector.JOB, *collector.BACKENDS, name)
    # Percentage changes require a nonzero control in each contributing pair.
    percentage_pairs = sum(control != 0 for control, _ in absolute_pairs)
    comparison = statistics["comparisons"]["swcNext_vs_oxc"]["metrics"]
    entry = comparison[name] if percentage_pairs >= 3 else None
    interval = (entry or {}).get("ci95_change_pct") or [None, None]
    return {
        "control_median": (arms[0] or {}).get("median"), "candidate_median": (arms[1] or {}).get("median"),
        "control_samples": (arms[0] or {}).get("count", 0), "candidate_samples": (arms[1] or {}).get("count", 0),
        "pairs": percentage_pairs,
        "change_pct": (entry or {}).get("median_change_pct"),
        "ci95_low_pct": interval[0], "ci95_high_pct": interval[1],
        "control_p95_over_median": (arms[0] or {}).get("p95_over_median"),
        "candidate_p95_over_median": (arms[1] or {}).get("p95_over_median"),
        "direction": measure._direction(*interval),
    }


def _stage_evidence(run: Mapping[str, Any]) -> dict[str, Any]:
    """Project checked endpoints without treating inner passes as independent trials."""
    source_bytes = sum(row["bytes"] for row in run["workload"]["files"])
    rounds = run["conditions"]["inner_rounds"]
    bytes_per_child = source_bytes * rounds
    stages = {}
    for name, endpoint in STAGE_ENDPOINTS.items():
        samples = [measure.Sample(
            variant=row["variant"], job=collector.JOB, ordinal=row["ordinal"],
            warmup=row["warmup"], valid=row["valid"],
            metrics={"wall_ns": sum(inner[endpoint] for inner in row["probe"]["samples"])
                if row["valid"] else None},
        ) for row in run["samples"]]
        statistics = measure.summarize({
            "samples": [sample.as_json() for sample in samples],
            "variants": dict.fromkeys(collector.BACKENDS), "variant_order": list(collector.BACKENDS),
            "jobs": {collector.JOB: {}}, "conditions": run["conditions"],
        })[collector.JOB]
        rates = {}
        for arm, backend in zip(("control", "candidate"), collector.BACKENDS, strict=True):
            values = [bytes_per_child * 1e9 / (2**20 * sample.metrics["wall_ns"])
                for sample in samples if sample.variant == backend and sample.valid and not sample.warmup]
            rates[f"{arm}_median"] = median(values) if values else None
            rates[f"{arm}_samples"] = len(values)
        stages[name] = {"endpoint": endpoint, "wall_ns": _compact_metric(statistics, samples, "wall_ns"),
            "throughput_mib_s": rates}
    return {
        "aggregation": "serial-total-per-child-v1", "sample_unit": "valid-nonwarmup-child-ordinal-v1",
        "inner_rounds": rounds, "source_manifest_sha256": run["workload"]["source_manifest_sha256"],
        "source_bytes_per_round": source_bytes, "source_bytes_per_child": bytes_per_child,
        "wall_scope": collector.NATIVE_METADATA["timing"], "resource_scope": STAGE_RESOURCE_SCOPE,
        "cell_status": run["cell_status"], "stages": stages,
    }


def from_run(
    run: Mapping[str, Any], *, replay: native_replay.ReplayResult,
    evidence: Mapping[str, tuple[str, bytes]], experiment_id: str, title: str,
    hypotheses: Sequence[str], control: str, candidate: str, decision: Decision, reason: str,
    corpus_provenance: str, corpus_reconstructible: bool = False,
    primary_metric: PrimaryMetric = "wall_ns", complexity: Mapping[str, Any] | None = None,
    commit: str | None = None,
) -> dict[str, Any]:
    """Record the projection that the archived inputs alone can replay."""
    if replay.collector_hook_checked:
        raise ValueError("caller-supplied issuer hooks have no archived verification receipt")
    expected_roles = {"run", "original_qualification", "entity_qualification"}
    if primary_metric not in METRICS:
        raise ValueError("primary metric is not a native whole-child metric")
    bound = replay.build_binding == "externally-pinned-at-start"
    if bound:
        expected_roles.add("build_receipt")
    if set(evidence) != expected_roles:
        raise ValueError("named raw evidence must match the original replay bindings")
    refs = {name: evidence_reference(path, raw) for name, (path, raw) in evidence.items()}
    _same(json.loads(evidence_payload(*evidence["run"])), run, "archived raw run")
    _same(run["statistics"], replay.statistics, "statistics")
    _same([run["cell_status"], run["claim_grade"], run["evidence_class"]],
        [replay.cell_status, False, "controlled-exploratory"], "run scope")
    workload = run["workload"]
    files = workload["files"]
    _same([workload["source_manifest_sha256"], len(files), sum(row["entities"] for row in files)],
        [replay.source_manifest_sha256, replay.files, replay.entities], "workload denominator")
    for name in ("original_qualification", "entity_qualification"):
        if refs[name]["payload_sha256"] != workload[f"{name}_sha256"]:
            raise ValueError(f"{name} payload binding differs")
    binding = run["provenance"]["native_build"]
    _same(binding["status"], replay.build_binding, "build binding")
    build = None
    size = None
    if bound:
        if refs["build_receipt"]["payload_sha256"] != binding["receipt_sha256"]:
            raise ValueError("build receipt payload binding differs")
        receipt = json.loads(evidence_payload(*evidence["build_receipt"]))
        _same(receipt, binding["receipt"], "archived build receipt")
        if receipt["executable"]["sha256"] != workload["executable_sha256"]:
            raise ValueError("build receipt executable differs")
        size = receipt["executable"]["size_bytes"]
        state, observed = receipt["state"], receipt["build"]
        build = {
            "manifest_id": receipt["manifest_id"], "source_revision": state["source"]["revision"],
            "source_tree": state["source"]["tree"], "native_tree": state["source"]["native_tree"],
            "native_lock_sha256": state["native"]["lock_sha256"], "target": observed["target"],
            "requested_profile": observed["requested_profile"], "reported_profile": observed["reported_profile"],
            "features": observed["features"], "rustc": state["toolchain"]["rustc"], "cargo": state["toolchain"]["cargo"],
        }
    source = run["provenance"]["before"]
    host = source["host"]
    host_facts = {key: host[key] for key in (
        "system", "release", "arch", "cpu_model", "cpu_count", "memory_bytes", "class_id", "virtualization",
    )}
    host_facts.update({key: host.get(key) for key in ("performance_cores", "efficiency_cores")})
    host_facts.update(filesystem=source["filesystem"]["type"], solid_state=source["filesystem"].get("solid_state"),
        power_source=(host.get("power") or {}).get("source"), thermal_pressure=(host.get("thermal") or {}).get("pressure"))
    statistics = replay.statistics[collector.JOB]
    samples = [measure.Sample(**row) for row in run["samples"]]
    metrics = {name: _compact_metric(statistics, samples, name) for name in METRICS}
    conditions = run["conditions"]
    global_reasons = run["invalidation_reasons"]
    invalid = run["invalid_samples"] + run["invalid_warmups"]
    job = {"job": collector.JOB, "cell_status": replay.cell_status,
        "quarantine": "whole-cell" if global_reasons else "invalid-pairs" if invalid else "none",
        **{key: run[key] for key in ("invalid_samples", "invalid_warmups", "invalidation_reasons")},
        **{key: conditions[key] for key in ("scheduled_samples", "observed_samples")},
        "sample_reasons": sorted({reason for row in run["samples"] for reason in row["reasons"]}),
        "metrics": metrics}
    method = {key: conditions[key] for key in (
        "trials", "warmups", "inner_rounds", "native_passes_per_child", "interleaved", "schedule",
        "host_regime", "os_cache", "stopping_rule", "confidence_interval", "resource_scope",
    )}
    method.update(control=control, candidate=candidate,
        control_parser={"name": "oxc", "version": "0.159.0"},
        candidate_parser={"name": "swcNext", "version": "0.7.0"},
        executable_sha256=workload["executable_sha256"], executable_size_bytes=size,
        build_binding=replay.build_binding, build=build)
    payload = {
        "kind": "native-component", "id": experiment_id, "title": title, "date": run["started_utc"][:10],
        "hypotheses": list(hypotheses), "phase": "controlled-exploratory", "claim_grade": False,
        "subject": {"language": workload["language"], "projection": "js-ts-authored-entities-v1",
            "source_manifest_sha256": workload["source_manifest_sha256"], "files": replay.files,
            "source_bytes": sum(row["bytes"] for row in files), "entities": replay.entities,
            "zero_entity_files": sum(row["entities"] == 0 for row in files),
            "corpus_provenance": corpus_provenance, "corpus_reconstructible": corpus_reconstructible,
            "host": host_facts},
        "method": method,
        "bindings": {"workload_sha256": _sha256(native_replay._encoded(workload).encode()),
            "run_schema": run["schema"], **refs, "build_receipt": refs.get("build_receipt"),
            "collector_hook_checked": replay.collector_hook_checked, "limitations": list(replay.limitations)},
        "results": [job], "stage_evidence": _stage_evidence(run),
        "complexity": dict(complexity) if complexity is not None else {"lines_changed": 0},
        "verdict": {"decision": decision, "primary_job": collector.JOB, "primary_metric": primary_metric,
            "change_pct": metrics[primary_metric]["change_pct"] if replay.cell_status == "complete" else None,
            "reason": reason, "kept": "neither", "commit": commit},
    }
    return NativeComponentExperiment.model_validate(payload).model_dump(mode="json")


def read_archived_evidence(path: Path) -> tuple[str, bytes]:
    """Read exact archived bytes under a portable repository-relative reference."""
    resolved = path.resolve(strict=True)
    try:
        relative = resolved.relative_to(Path.cwd())
    except ValueError as error:
        raise ValueError("store native experiment evidence inside the repository before recording") from error
    return relative.as_posix(), resolved.read_bytes()


def replay_and_build(
    run: Mapping[str, Any],
    *,
    evidence: Mapping[str, tuple[str, bytes]],
    **assessment: Any,
) -> dict[str, Any]:
    """Recompute component statistics before constructing a persisted record."""
    build = evidence.get("build_receipt")
    result = native_replay.replay(
        run,
        original_qualification_raw=evidence_payload(*evidence["original_qualification"]),
        entity_qualification_raw=evidence_payload(*evidence["entity_qualification"]),
        build_receipt_raw=evidence_payload(*build) if build is not None else None,
    )
    return from_run(run, replay=result, evidence=evidence, **assessment)


def verify_archived_experiment(experiment: Mapping[str, Any]) -> None:
    """Rebuild a component record from its linked evidence before reporting it."""
    bindings = experiment["bindings"]
    roles = ("run", "original_qualification", "entity_qualification", "build_receipt")
    evidence = {
        role: read_archived_evidence(Path(bindings[role]["path"]))
        for role in roles
        if bindings[role] is not None
    }
    run = json.loads(evidence_payload(*evidence["run"]))
    subject = experiment["subject"]
    method = experiment["method"]
    verdict = experiment["verdict"]
    reconstructed = replay_and_build(
        run,
        evidence=evidence,
        experiment_id=experiment["id"],
        title=experiment["title"],
        hypotheses=experiment["hypotheses"],
        control=method["control"],
        candidate=method["candidate"],
        decision=verdict["decision"],
        reason=verdict["reason"],
        corpus_provenance=subject["corpus_provenance"],
        corpus_reconstructible=subject["corpus_reconstructible"],
        primary_metric=verdict["primary_metric"],
        complexity=experiment["complexity"],
        commit=verdict["commit"],
    )
    if experiment.get("stage_evidence") is None:
        # Older compact records predate this projection, while their raw runs still replay.
        if "stage_evidence" in experiment:
            reconstructed["stage_evidence"] = None
        else:
            reconstructed.pop("stage_evidence")
    if reconstructed != experiment:
        raise ValueError("native experiment differs from its archived measurements and receipts")

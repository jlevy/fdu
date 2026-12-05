"""Pre-validate a Python declaration timing receipt for the FDU performance loop.

Version 1 of the adapter receipt identifies the measured work and carries raw
pairs. It does not attest to a preregistered schedule or host pressure before
and after each sample. This tool emits a preflight record. The experiment
recorder requires a run document from a controlled collector that captured
those observations and passed the real-tree loop's claim gates.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
from dataclasses import asdict, dataclass, field
from importlib import import_module
from pathlib import Path
from typing import Any, Literal

HERE = Path(__file__).resolve().parent
PROJECT_ROOT = HERE.parents[2]
sys.path.insert(0, str(HERE))
benchmark = import_module("benchmark-python-declarations")
require = benchmark.require

ARMS = ("ruff", "cpython")
SCOPE = "paired end-to-end worker adapter workloads, not parser-core timings"
CPU_PARTS = ("driver_user", "driver_system", "child_user", "child_system", "user", "system")
TIMING_FIELDS = frozenset(
    ["wall_ns", "request_bytes", "response_bytes", *(f"{name}_cpu_ns" for name in CPU_PARTS)]
)


@dataclass(frozen=True, slots=True)
class TimingPreflight:
    """Verified identities for one same-work adapter receipt."""

    timing_receipt_sha256: str
    qualification_sha256: str
    source_manifest_sha256: str
    input_sha256: str
    facts_sha256: str
    executable_sha256: dict[str, str]
    adapter_sha256: dict[str, str]
    adapter_revision: str | None
    cohort: str
    files: int
    source_bytes: int
    declarations: int
    pairs: int
    schema: str = "fdu.scanner-timing-preflight/v1"
    scope: str = SCOPE
    eligibility: Literal["exploratory-only"] = field(init=False, default="exploratory-only")


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def json_document(data: bytes) -> dict[str, Any]:
    document = json.loads(
        data,
        object_pairs_hook=benchmark.protocol.unique_json_object,
        parse_constant=benchmark.protocol.reject_json_constant,
    )
    if not isinstance(document, dict):
        raise ValueError("expected one timing or qualification object")
    return document


def match_fields(report: dict[str, Any], expected: dict[str, Any]) -> None:
    for field, value in expected.items():
        observed = report.get(field)
        if type(observed) is not type(value) or observed != value:
            raise ValueError(f"timing receipt differs from independently verified {field}")


def check_arm(arm: Any) -> None:
    require(isinstance(arm, dict) and set(arm) == TIMING_FIELDS, "invalid timed arm fields")
    require(
        all(type(value) is int and value >= 0 for value in arm.values())
        and all(arm[key] > 0 for key in ("wall_ns", "request_bytes", "response_bytes")),
        "invalid timed arm metrics",
    )
    for kind in ("user", "system"):
        require(
            arm[f"{kind}_cpu_ns"] == arm[f"driver_{kind}_cpu_ns"] + arm[f"child_{kind}_cpu_ns"],
            "timed arm CPU total disagrees with driver and worker",
        )


def check_measurements(report: dict[str, Any]) -> tuple[int, int, int]:
    match_fields(report, {"schema": 1, "scope": SCOPE, "warmups_per_arm": 1})
    warmups = report.get("warmups")
    require(isinstance(warmups, dict) and set(warmups) == set(ARMS), "missing paired warmups")
    for arm in ARMS:
        check_arm(warmups[arm])

    pairs = report.get("pairs")
    require(isinstance(pairs, list) and pairs, "missing raw timing pairs")
    for ordinal, pair in enumerate(pairs):
        require(
            isinstance(pair, dict) and set(pair) == {"order", "timings"},
            "unexpected or invalid raw timing pair fields",
        )
        order = list(ARMS if ordinal % 2 == 0 else reversed(ARMS))
        require(pair["order"] == order, "timing pair order does not alternate")
        timings = pair["timings"]
        require(
            isinstance(timings, dict) and set(timings) == set(ARMS), "incomplete timing pair"
        )
        for arm in ARMS:
            check_arm(timings[arm])
            for field in ("request_bytes", "response_bytes"):
                require(
                    timings[arm][field] == warmups[arm][field],
                    "timed arm transport differs from its full-corpus warmup",
                )
        for field, direction in (("request_bytes", "inputs"), ("response_bytes", "outputs")):
            require(
                timings["ruff"][field] == timings["cpython"][field],
                f"timed arms used different framed {direction}",
            )
    return len(pairs), warmups["ruff"]["request_bytes"], warmups["ruff"]["response_bytes"]


def request_bytes(sources: list[tuple[str, bytes]]) -> int:
    # The runner sends one four-byte length prefix and one canonical request per file.
    return sum(
        4 + len(benchmark.canonical({"id": ordinal, "sourceName": name, "source": source.decode()}))
        for ordinal, (name, source) in enumerate(sources)
    )


def check_response_bytes(observed: int, records: list[list[dict[str, Any]]]) -> None:
    expected = sum(
        4 + len(benchmark.canonical({"status": "complete", "id": ordinal, "payload": payload}))
        for ordinal, payload in enumerate(records)
    )
    require(observed == expected, "timed transport differs from qualified output")


def adapter_hashes(revision: str | None) -> dict[str, str]:
    adapters = [
        Path(benchmark.__file__).resolve(),
        Path(benchmark.corpus.__file__).resolve(),
        Path(benchmark.protocol.__file__).resolve(),
        Path(benchmark.benchmark.__file__).resolve(),
        HERE.parent / "compare_retained_python_corpus.py",
        HERE.parent / "compare_python_native_candidate.py",
    ]
    if revision is None:
        return {path.name: benchmark.file_sha256(path) for path in adapters}

    # Archived receipts can outlive an adapter change. Read the exact committed
    # bytes recorded in the receipt without switching the current checkout.
    require(re.fullmatch(r"[0-9a-f]{40}", revision) is not None, "adapter requires a full commit")
    git = ["git", "-C", str(PROJECT_ROOT)]
    pinned = subprocess.check_output(
        [*git, "rev-parse", "--verify", f"{revision}^{{commit}}"], text=True
    ).strip()
    require(pinned == revision, "adapter revision does not identify the exact commit")
    return {
        path.name: sha256(
            subprocess.check_output([*git, "show", f"{pinned}:{path.relative_to(PROJECT_ROOT)}"])
        )
        for path in adapters
    }


def prevalidate(
    timing: bytes,
    qualification: bytes,
    *,
    repo: Path,
    candidate: Path,
    adapter_revision: str | None = None,
) -> TimingPreflight:
    require(
        __debug__ and sys.implementation.name == "cpython" and sys.version_info[:3] == (3, 12, 13),
        "preflight requires CPython 3.12.13 without optimization",
    )
    report = json_document(timing)
    pairs, input_bytes, output_bytes = check_measurements(report)
    receipt = json_document(qualification)
    name, cohort, files = benchmark.qualified_cohort(receipt)
    executable_hashes = {
        "ruff": benchmark.file_sha256(candidate.resolve(strict=True)),
        "cpython": benchmark.file_sha256(Path(sys.executable).resolve(strict=True)),
    }
    require(
        executable_hashes["ruff"] == receipt["candidate_executable_sha256"],
        "candidate executable differs from the qualification",
    )
    measured_adapters = adapter_hashes(adapter_revision)
    input_sha256 = sha256(benchmark.canonical(files))
    qualification_sha256 = sha256(qualification)
    match_fields(
        report,
        {
            "projection": receipt["projection"],
            "oracle": receipt["oracle"],
            "corpus": {"name": name, "commit": cohort["commit"], "roots": cohort["roots"]},
            "files": cohort["files"],
            "bytes": cohort["bytes"],
            "declarations": cohort["declarations"],
            "source_manifest_sha256": receipt["source_manifest_sha256"],
            "input_sha256": input_sha256,
            "qualification_sha256": qualification_sha256,
            "executables_sha256": executable_hashes,
            "adapter_sha256": measured_adapters,
        },
    )
    sources = benchmark.load_sources(repo.resolve(strict=True), receipt, cohort, files)
    require(input_bytes == request_bytes(sources), "timed transport differs from qualified input")
    records = [json.loads(rows) for rows in benchmark.reference_records(sources, files)]
    check_response_bytes(output_bytes, records)
    facts = [[path, rows] for (path, _), rows in zip(sources, records, strict=True)]
    facts_sha256 = sha256(benchmark.canonical(facts))
    match_fields(report, {"facts_sha256": facts_sha256})

    return TimingPreflight(
        timing_receipt_sha256=sha256(timing),
        qualification_sha256=qualification_sha256,
        source_manifest_sha256=receipt["source_manifest_sha256"],
        input_sha256=input_sha256,
        facts_sha256=facts_sha256,
        executable_sha256=executable_hashes,
        adapter_sha256=measured_adapters,
        adapter_revision=adapter_revision,
        cohort=name,
        files=cohort["files"],
        source_bytes=cohort["bytes"],
        declarations=cohort["declarations"],
        pairs=pairs,
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--timing-receipt", type=Path, required=True)
    parser.add_argument("--qualification", type=Path, required=True)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--adapter-revision", help="exact harness commit for an archived receipt")
    args = parser.parse_args()
    try:
        result = prevalidate(
            args.timing_receipt.read_bytes(),
            args.qualification.read_bytes(),
            repo=args.repo,
            candidate=args.candidate,
            adapter_revision=args.adapter_revision,
        )
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        parser.error(str(error))
    print(json.dumps(asdict(result), indent=2))


if __name__ == "__main__":
    main()

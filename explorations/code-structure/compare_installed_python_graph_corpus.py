"""Check installed Python graph capture and path writers against pinned originals."""

from __future__ import annotations

import argparse
import hashlib
import importlib.metadata
import json
import os
import subprocess
import sys
import tempfile
import zipfile
from dataclasses import asdict
from importlib.machinery import EXTENSION_SUFFIXES
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_explicit_python_graph_corpus import (
    COHORTS,
    PRODUCER,
    check_receipt,
    exact,
    file_hash,
    limits_for,
    relative_path,
    stage_originals,
)
from compare_explicit_python_graph_wire_corpus import CAP, MODES, qualify_wire_facts
from graph_verify import PYTHON_UNIT
from qualify_captured_python_module_inventory import strict_json, write_text_atomic
from qualify_prepared_metadata_graph import require
from qualify_prepared_python_graph import cpython_facts

ROOT = Path(__file__).resolve().parents[2]
ARTIFACTS = ("graph.json", "graph.jsonl", "metadata.json")


def checked_wheel(wheel, loaded_modules):
    distribution = importlib.metadata.distribution("fdu")
    native = Path(loaded_modules["fdu._native"])
    require(
        native.name in {f"_native{suffix}" for suffix in EXTENSION_SUFFIXES},
        "loaded fdu._native is not a native extension",
    )
    native_member = f"fdu/{native.name}"
    runtime = {
        "fdu/__init__.py": loaded_modules["fdu"],
        "fdu/_api.py": loaded_modules["fdu._api"],
        "fdu/_models.py": loaded_modules["fdu._models"],
        native_member: native,
    }
    for member, path in runtime.items():
        installed = Path(distribution.locate_file(member)).resolve()
        require(
            installed == Path(path).resolve() and not installed.is_relative_to(ROOT),
            f"{member}: runtime must come from the installed wheel outside the candidate checkout",
        )

    hashes = {}
    with zipfile.ZipFile(wheel) as archive:
        package = [
            item.filename
            for item in archive.infolist()
            if not item.is_dir() and item.filename.startswith("fdu/")
        ]
        require(len(package) == len(set(package)), "wheel has duplicate package files")
        missing = sorted(runtime.keys() - set(package))
        require(not missing, f"wheel omits loaded runtime files: {', '.join(missing)}")
        for member in package:
            parts = PurePosixPath(member)
            require(
                parts.as_posix() == member and ".." not in parts.parts and "\\" not in member,
                f"{member}: invalid wheel package path",
            )
            source = archive.read(member)
            digest = hashlib.sha256(source).hexdigest()
            require(
                file_hash(Path(distribution.locate_file(member))) == digest,
                f"{member}: wheel differs",
            )
            hashes[member] = digest
    return {
        "distribution": distribution.version,
        "sha256": file_hash(wheel),
        "native_extension": native_member,
        "package": hashes,
    }


def ordinary_report(capture, originals, metric_ready):
    report = capture.report().as_dict()
    require(bool(report["analysis"]) is metric_ready, "ordinary analysis request differs")
    require(report["status"]["complete"] is True, "ordinary report is incomplete")
    rows = [
        row
        for section in report["reports"]
        if section["view"] == "files"
        for row in section["files"]
    ]
    files = {row["path"]: row["bytes"] for row in rows if row["kind"] == "file"}
    require(
        len(files) == sum(row["kind"] == "file" for row in rows)
        and files == {name: len(source) for name, source in originals.items()},
        "ordinary report files differ from retained original sizes",
    )
    return {name: report[name] for name in ("reports", "analysis", "scanned", "status")}


def check_python_summary(document, summary, facts, limits):
    require(
        summary["snapshot"] == document["inventory"]["snapshot"]
        and exact(summary["limits"], limits),
        "installed writer changed snapshot identity or limits",
    )
    producers = document["inventory"]["producers"]
    expected = {"id": PRODUCER, "version": 1, "options_fingerprint": 0}
    require(
        len(producers) == 1
        and all(exact(producers[0].get(key), value) for key, value in expected.items())
        and exact(summary["producer"], PRODUCER)
        and exact(summary["producer_version"], 1)
        and exact(summary["options_fingerprint"], 0),
        "installed writer did not name the pinned producer",
    )
    shared = {
        **{
            key: facts[key]
            for key in ("files", "prepared", "refused", "bytes_read", "declarations")
        },
        "producer": PRODUCER,
        "inapplicable": 0,
    }
    require(
        all(exact(summary.get(key), value) for key, value in shared.items()), "writer totals differ"
    )
    charge = summary["admitted_bytes"]
    require(
        type(charge) is int and facts["bytes_read"] <= charge <= limits["retained_bytes"],
        "writer reported impossible admitted bytes",
    )
    expected_coverage = {
        **shared,
        "unit": PYTHON_UNIT,
        "complete": facts["refused"] == 0,
        "admitted_bytes": charge,
    }
    require(
        exact(document["summary"]["coverage"]["units"], [expected_coverage]),
        "returned preparation did not match graph summary coverage",
    )


def run_mode(fdu, source, originals, expected, mode, limits, raw_dir, probe):
    metric_ready = mode == "metric-ready"
    scan = fdu.ScanOptions(read_controls=False)
    profile = fdu.AnalysisOptions(analyze=fdu.Analysis.ALL if metric_ready else fdu.Analysis.NONE)
    capture = fdu.prepare_graph(source, cache=fdu.CachePolicy.OFF, scan=scan, analysis=profile)
    before = ordinary_report(capture, originals, metric_ready)
    raw_dir.mkdir()
    capture.write_metadata(raw_dir / "metadata.json", format="json")
    receipts = [
        asdict(
            capture.write_python(
                raw_dir / destination,
                worker=probe,
                limits=fdu.PythonAdmissionLimits(**limits),
                format=encoding,
            )
        )
        for destination, encoding in (("graph.json", "json"), ("graph.jsonl", "jsonl"))
    ]
    require(exact(receipts[0], receipts[1]), "encodings returned different preparation counts")
    require(
        exact(before, ordinary_report(capture, originals, metric_ready)), "graph altered report"
    )
    raw = {name: (raw_dir / name).read_bytes() for name in ARTIFACTS}
    document, _, facts = qualify_wire_facts(raw, originals, expected, mode, limits)
    require(document["inventory"]["snapshot"] == capture.snapshot, "capture token differs")
    check_python_summary(document, receipts[0], facts, limits)
    write_text_atomic(raw_dir / "writer.json", repr_json(receipts), encoding="utf-8")
    write_text_atomic(raw_dir / "report.json", repr_json(before), encoding="utf-8")
    return {
        **facts,
        "exact": not facts["mismatches"],
        "snapshot": capture.snapshot,
        "raw_sha256": {path.name: file_hash(path) for path in raw_dir.iterdir()},
    }


def repr_json(value):
    return json.dumps(value, indent=2) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cohort", choices=COHORTS, required=True)
    for name in ("repo", "qualification", "probe", "wheel", "scratch", "output", "raw-dir"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    if (
        not args.probe.is_absolute()
        or not args.probe.is_file()
        or not os.access(args.probe, os.X_OK)
    ):
        parser.error("--probe must select an absolute executable file")
    if args.raw_dir.exists() or args.output.exists():
        parser.error("the raw and summary destinations must be fresh")

    import fdu
    from fdu import _api, _models, _native

    modules = (fdu, _api, _models, _native)
    installed = checked_wheel(args.wheel, {module.__name__: module.__file__ for module in modules})
    before_probe = file_hash(args.probe)
    cohort = COHORTS[args.cohort]
    qualification = strict_json(args.qualification.read_bytes())
    check_receipt(qualification, cohort)
    require(qualification["candidate_executable_sha256"] == before_probe, "probe digest differs")
    args.raw_dir.mkdir(parents=True)

    def git(*args):
        return subprocess.check_output(["git", "-C", ROOT, *args], text=True).strip()

    summary = {
        "schema": 1,
        "scope": "installed-wheel-python-declaration-graph",
        "cohort": args.cohort,
        "candidate_commit": git("rev-parse", "HEAD"),
        "candidate_tree": git("rev-parse", "HEAD^{tree}"),
        "source_clean": not git("status", "--porcelain", "--untracked-files=no"),
        "source_commit": cohort["commit"],
        "source_manifest_sha256": cohort["inventory"],
        "qualification_sha256": file_hash(args.qualification),
        "worker_sha256": before_probe,
        "wheel": installed,
        "oracle": qualification["oracle"],
        "modes": {},
    }
    with tempfile.TemporaryDirectory(
        prefix="installed-python-graph-", dir=args.scratch
    ) as directory:
        source = Path(directory) / "originals"
        stage_originals(args.repo, cohort, qualification, source)
        paths = {
            row["path"]: source.joinpath(*relative_path(row["path"]).parts)
            for row in qualification["files"]
        }
        originals = {name: path.read_bytes() for name, path in paths.items()}
        expected = {name: cpython_facts(raw, name) for name, raw in originals.items()}
        require(
            sum(map(len, expected.values())) == cohort["declarations"], "native denominator changed"
        )
        for mode in MODES:
            limits = limits_for(cohort)
            if mode == "source-capped":
                limits["source_bytes"] = CAP
            mode_dir = args.raw_dir / mode
            try:
                result = run_mode(
                    fdu, source, originals, expected, mode, limits, mode_dir, args.probe
                )
            except (AssertionError, KeyError, OSError, TypeError, ValueError) as error:
                result = {
                    "exact": False,
                    "mismatches": [{"error": str(error)}],
                    "raw_sha256": {path.name: file_hash(path) for path in mode_dir.glob("*")},
                }
            summary["modes"][mode] = result
            require(
                all(path.read_bytes() == originals[name] for name, path in paths.items()),
                "original changed",
            )
    require(file_hash(args.probe) == before_probe, "selected worker changed during qualification")
    require(
        checked_wheel(args.wheel, {module.__name__: module.__file__ for module in modules})
        == installed,
        "installed wheel changed during replay",
    )
    summary["exact"] = summary["source_clean"] and all(
        row["exact"] for row in summary["modes"].values()
    )
    write_text_atomic(args.output, repr_json(summary), encoding="utf-8")
    return 0 if summary["exact"] else 2


if __name__ == "__main__":
    raise SystemExit(main())

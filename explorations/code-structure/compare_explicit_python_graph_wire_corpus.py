"""Qualify complete public Python graph exports against registered original Git blobs."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
import tempfile
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_explicit_python_graph_corpus import (
    COHORTS,
    build_provenance,
    check_receipt,
    file_hash,
    limits_for,
    relative_path,
    run_request,
    stage_originals,
)
from qualify_captured_python_graph_revisions import validate_export_shapes
from qualify_captured_python_module_inventory import strict_json, write_text_atomic
from qualify_prepared_metadata_graph import require
from qualify_prepared_python_graph import compare_capture_encodings, cpython_facts, entity_facts

TEST = "content::content_analysis::source_capture_tests::explicit_python_corpus::explicit_python_wire_corpus"
MODES = ("metadata", "metric-ready", "source-capped")
CAP = 4096


def qualify_graph(directory, originals, expected, mode, limits):
    sources = {name for name, raw in originals.items() if len(raw) <= limits["source_bytes"]}
    refused = len(originals) - len(sources)
    raw = {
        name: (directory / name).read_bytes()
        for name in ("graph.json", "graph.jsonl", "metadata.json", "writer.json")
    }
    validate_export_shapes({mode: (raw["graph.json"], raw["graph.jsonl"])})
    document = compare_capture_encodings(
        raw["graph.json"], raw["graph.jsonl"], raw["metadata.json"], refused == 0
    )
    inventory = document["inventory"]
    require(inventory["scope"]["admission_limits"] == limits, "writer changed admission limits")
    files = {node["path"]: node for node in document["nodes"] if node["kind"] == "file"}
    require(
        len(files) == sum(node["kind"] == "file" for node in document["nodes"]),
        "duplicate file path",
    )
    require(files.keys() == originals.keys(), "graph file inventory differs from pinned inputs")
    entities = defaultdict(list)
    for node in document["nodes"]:
        if node["kind"] == "entity":
            entities[node["file"]].append(node)
    mismatches = []
    for name, source in originals.items():
        node = files[name]
        key = "f:r0:u:" + os.fsencode(Path(*relative_path(name).parts)).hex()
        require(node["root"] == "r0" and node["key"] == key, f"{name}: retained key differs")
        require(node["attrs"]["size"] == len(source), f"{name}: original byte extent differs")
        coverage = node["coverage"][0]
        outcome = {key: value for key, value in coverage.items() if key not in ("unit", "producer")}
        accepted = name in sources
        expected_outcome = (
            {"outcome": "complete"}
            if accepted
            else {"outcome": "capped", "stage": "admission", "reason": "source_bytes"}
        )
        observed = entity_facts(entities.get(key, []), key)
        expected_rows = expected[name] if accepted else []
        if outcome != expected_outcome or observed != expected_rows:
            mismatches.append(
                {
                    "file": name,
                    "observed_outcome": outcome,
                    "expected_outcome": expected_outcome,
                    "observed": observed,
                    "expected": expected_rows,
                }
            )
    declarations = sum(len(expected[name]) for name in sources)
    bytes_read = sum(len(originals[name]) for name in sources)
    ready = mode == "metric-ready"
    receipt = strict_json(raw["writer.json"])
    require(
        receipt["schema"] == 1
        and receipt["mode"] == mode
        and receipt["snapshot"] == inventory["snapshot"]
        and receipt["metric_report_preserved"] is True
        and receipt["metric_cache_ready_before"] is ready
        and receipt["metric_cache_ready_after"] is ready
        and receipt["metadata_store_absent"] is (not ready),
        "writer lost capture identity or metric state",
    )
    require(len(receipt["encodings"]) == 2, "both writer results are required")
    require(
        receipt["encodings"][0] == receipt["encodings"][1], "writer outcomes differ by encoding"
    )
    report = receipt["encodings"][0]
    expected_report = {
        "snapshot": inventory["snapshot"],
        "files": len(originals),
        "prepared": len(sources),
        "refused": refused,
        "inapplicable": 0,
        "worker_starts": int(bool(sources)),
        "bytes_read": bytes_read,
        "declarations": declarations,
        "limits": limits,
    }
    if any(report.get(key) != value for key, value in expected_report.items()):
        mismatches.append(
            {
                "error": "writer workload totals differ",
                "observed": report,
                "expected": expected_report,
            }
        )
    return {
        "exact": not mismatches,
        "files": len(originals),
        "prepared": len(sources),
        "refused": refused,
        "declarations": declarations,
        "bytes_read": bytes_read,
        "zero_entity_files": sum(not expected[name] for name in sources),
        "mismatches": mismatches,
        "raw_sha256": {name: hashlib.sha256(value).hexdigest() for name, value in raw.items()},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cohort", choices=COHORTS, required=True)
    for name in (
        "repo",
        "qualification",
        "reader",
        "probe",
        "scratch",
        "output",
        "raw-dir",
        "reader-build",
        "native-build",
    ):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    for binary in (args.reader, args.probe):
        if not binary.is_absolute() or not binary.is_file() or not os.access(binary, os.X_OK):
            parser.error("the reader and native probe must be explicit absolute executable paths")
    if args.output.exists() or args.raw_dir.exists():
        parser.error("the report and raw output directory must be fresh")
    raw_qualification = args.qualification.read_bytes()
    qualification = strict_json(raw_qualification)
    cohort = COHORTS[args.cohort]
    check_receipt(qualification, cohort)
    provenance = build_provenance(args.reader, args.reader_build, args.probe, args.native_build)
    require(
        qualification.get("candidate_executable_sha256")
        == provenance["probe"]["executable_sha256"],
        "reader selected a different provider binary from the source qualification",
    )
    args.raw_dir.mkdir(parents=True)
    result = {
        "schema": 1,
        "scope": "public-python-graph-wire-whole-project",
        "cohort": args.cohort,
        "source_commit": cohort["commit"],
        "source_manifest_sha256": cohort["inventory"],
        "qualification_sha256": hashlib.sha256(raw_qualification).hexdigest(),
        "build": provenance,
        "oracle": {"name": "CPython AST and tokenize", "version": "3.12.13"},
        "modes": {},
    }
    with tempfile.TemporaryDirectory(prefix="explicit-python-wire-", dir=args.scratch) as temporary:
        source = Path(temporary) / "originals"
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
            directory = args.raw_dir / mode
            run = run_request(
                args.reader,
                args.probe,
                source,
                directory,
                args.qualification,
                mode,
                limits,
                test=TEST,
            )
            for stream in ("stdout", "stderr"):
                write_text_atomic(
                    args.raw_dir / f"{mode}.{stream}.txt", run[stream], encoding="utf-8"
                )
            try:
                require(run["error"] is None, run["error"])
                mode_result = qualify_graph(directory, originals, expected, mode, limits)
            except (AssertionError, KeyError, OSError, TypeError, ValueError) as error:
                mode_result = {"exact": False, "mismatches": [{"error": str(error)}]}
            for name, path in paths.items():
                if path.read_bytes() != originals[name]:
                    mode_result["exact"] = False
                    mode_result["mismatches"].append(
                        {"file": name, "error": "staged original changed"}
                    )
            result["modes"][mode] = mode_result
    require(
        file_hash(args.reader) == provenance["reader"]["executable_sha256"]
        and file_hash(args.probe) == provenance["probe"]["executable_sha256"],
        "reader or probe changed during replay",
    )
    result["exact"] = provenance["source_clean"] and all(
        row["exact"] for row in result["modes"].values()
    )
    write_text_atomic(args.output, json.dumps(result, indent=2) + "\n", encoding="utf-8")
    return 0 if result["exact"] else 2


if __name__ == "__main__":
    raise SystemExit(main())

"""Check the explicit graph CLI against qualified original Python Git blobs."""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_explicit_python_graph_corpus import (
    COHORTS,
    PRODUCER,
    check_receipt,
    exact,
    file_hash,
    limits_for,
    relative_path,
    retained_declaration_charge,
    stage_originals,
)
from compare_explicit_python_graph_wire_corpus import CAP, qualify_document_facts
from graph_verify import PYTHON_UNIT, verify_document, verify_json_lines
from qualify_captured_python_graph_revisions import (
    native_records,
    validate_export_shapes,
    validate_graph_shape,
)
from qualify_captured_python_module_inventory import (
    strict_json,
    write_bytes_atomic,
    write_text_atomic,
)
from qualify_prepared_metadata_graph import require
from qualify_prepared_python_graph import cpython_facts

ROOT = Path(__file__).resolve().parents[2]


def run_to_file(directory, name, invocation, expected_exit=0):
    target = directory / name
    run = subprocess.run(invocation, capture_output=True, check=False, timeout=1800)
    write_bytes_atomic(target, run.stdout)
    write_text_atomic(
        directory / (name + ".stderr"),
        run.stderr.decode("utf-8", errors="replace"),
        encoding="utf-8",
    )
    require(
        run.returncode == expected_exit,
        f"{name}: expected exit {expected_exit}, got {run.returncode}",
    )
    return run.stdout


def stream_document(stream):
    rows = native_records(stream)
    return {
        "schema": rows[0]["schema"],
        "inventory": rows[0]["inventory"],
        "nodes": [row["node"] for row in rows if row["record"] == "node"],
        "edges": [row["edge"] for row in rows if row["record"] == "edge"],
        "summary": rows[-1]["summary"],
    }


def path_inventory(document):
    items = [node for node in document["nodes"] if node["kind"] != "entity"]
    return {
        node["key"]: {name: value for name, value in node.items() if name != "coverage"}
        for node in items
    }


def declaration_row_bytes(receipt):
    outputs = receipt["encodings"]
    require(
        exact(receipt["schema"], 1) and receipt["mode"] == "metadata" and len(outputs) == 2,
        "expected both Rust metadata-capture writer receipts",
    )
    stride = outputs[0]["row_bytes"]
    require(
        type(stride) is int
        and stride > 0
        and all(
            output["producer"] == PRODUCER
            and exact(output["version"], 1)
            and exact(output["row_bytes"], stride)
            for output in outputs
        ),
        "Rust writer receipts disagree on the selected declaration representation",
    )
    return stride


def check_unit(document, facts, sources, limits, row_bytes):
    producers = document["inventory"]["producers"]
    identity = {"id": PRODUCER, "version": 1, "options_fingerprint": 0}
    require(
        len(producers) == 1 and all(exact(producers[0].get(k), v) for k, v in identity.items()),
        "graph does not identify the pinned producer",
    )
    units = document["summary"]["coverage"]["units"]
    require(len(units) == 1, "graph did not emit one Python coverage summary")
    admitted = retained_declaration_charge(sources, facts["declarations"], row_bytes)
    require(
        admitted is not None and admitted <= limits["retained_bytes"],
        "independent declaration charge exceeds the requested limit",
    )
    expected_unit = {
        **{
            key: facts[key]
            for key in ("files", "prepared", "refused", "bytes_read", "declarations")
        },
        "producer": PRODUCER,
        "unit": PYTHON_UNIT,
        "inapplicable": 0,
        "complete": facts["refused"] == 0,
        "admitted_bytes": admitted,
    }
    require(
        exact(units[0], expected_unit),
        "graph totals or admitted byte charge differ from the independent calculation",
    )


def graph_mode(directory, base, source, metadata, originals, expected, limits, probe, row_bytes):
    directory.mkdir()
    complete = all(len(data) <= limits["source_bytes"] for data in originals.values())
    args = [
        *base,
        "--extract=graph",
        "--graph-unit=python-declarations",
        f"--graph-python-worker={probe}",
    ]
    args.extend(f"--graph-{field.replace('_', '-')}={value}" for field, value in limits.items())
    expected_exit = 0 if complete else 2
    document = run_to_file(
        directory, "graph.json", [*args, "--format=json", str(source)], expected_exit
    )
    stream = run_to_file(
        directory, "graph.jsonl", [*args, "--format=jsonl", str(source)], expected_exit
    )
    validate_export_shapes({"python": (document, stream)})
    doc = strict_json(document)
    require(verify_document(doc) is complete, "unexpected document completeness")
    require(
        verify_json_lines(io.StringIO(stream.decode("utf-8"))) is complete,
        "unexpected stream completeness",
    )
    line_doc = stream_document(stream)
    captures = [doc, line_doc, metadata]
    require(
        len({item["inventory"]["snapshot"] for item in captures}) == len(captures),
        "independent CLI invocations unexpectedly share a capture identity",
    )
    whole_inventory = path_inventory(metadata)
    mismatches = []
    for encoding, observed in (("json", doc), ("jsonl", line_doc)):
        require(
            exact(path_inventory(observed), whole_inventory),
            f"{encoding}: Python and metadata paths or retained file attributes differ",
        )
        sources, facts = qualify_document_facts(observed, originals, expected, limits)
        check_unit(observed, facts, sources, limits, row_bytes)
        mismatches.extend({"encoding": encoding, **row} for row in facts["mismatches"])
    return {
        **facts,
        "exact": not mismatches,
        "mismatches": mismatches,
        "exit": expected_exit,
        "raw_sha256": {path.name: file_hash(path) for path in directory.iterdir()},
    }


def qualify_report(directory, base, source, metadata, originals):
    report = strict_json(
        run_to_file(
            directory,
            "report.json",
            [*base, "--format=json", "--view=files", "--limit=all", str(source)],
        )
    )
    require(report["status"]["complete"] is True, "ordinary report is incomplete")
    report_rows = [
        row
        for section in report["reports"]
        if section["view"] == "files"
        for row in section["files"]
        if row["kind"] == "file"
    ]
    files = {row["path"]: row["bytes"] for row in report_rows}
    graph_files = {
        node["path"]: node["attrs"]["size"] for node in metadata["nodes"] if node["kind"] == "file"
    }
    require(
        len(files) == len(report_rows)
        and exact(files, graph_files)
        and exact(files, {name: len(raw) for name, raw in originals.items()}),
        "CLI report and metadata graph files do not join to pinned originals",
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cohort", choices=COHORTS, required=True)
    for name in ("repo", "qualification", "probe", "executable", "scratch", "output", "raw-dir"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--rust-writer-receipt", type=Path, required=True)
    args = parser.parse_args()
    for executable in (args.executable, args.probe):
        if (
            not executable.is_absolute()
            or not executable.is_file()
            or not os.access(executable, os.X_OK)
        ):
            parser.error("select absolute executable files for fdu and the probe")
    if args.raw_dir.exists() or args.output.exists():
        parser.error("the raw and summary destinations must be fresh")

    item = COHORTS[args.cohort]
    qualification = strict_json(args.qualification.read_bytes())
    check_receipt(qualification, item)
    writer_raw = args.rust_writer_receipt.read_bytes()
    row_bytes = declaration_row_bytes(strict_json(writer_raw))
    writer_sha256 = hashlib.sha256(writer_raw).hexdigest()
    probe_sha256 = file_hash(args.probe)
    executable_sha256 = file_hash(args.executable)
    require(qualification["candidate_executable_sha256"] == probe_sha256, "probe digest differs")
    args.raw_dir.mkdir(parents=True)

    def git(*argv):
        return subprocess.check_output(["git", "-C", ROOT, *argv], text=True).strip()

    result = {
        "schema": 1,
        "scope": "cli-python-declaration-graph",
        "candidate_commit": git("rev-parse", "HEAD"),
        "candidate_tree": git("rev-parse", "HEAD^{tree}"),
        "source_clean": not git("status", "--porcelain", "--untracked-files=normal"),
        "fdu_executable_sha256": executable_sha256,
        "worker_sha256": probe_sha256,
        "qualification_sha256": file_hash(args.qualification),
        "rust_writer_sha256": writer_sha256,
        "declaration_row_bytes": row_bytes,
        "cohort": args.cohort,
        "source_commit": item["commit"],
        "source_manifest_sha256": item["inventory"],
        "oracle": qualification["oracle"],
        "modes": {},
    }
    with tempfile.TemporaryDirectory(prefix="cli-python-graph-", dir=args.scratch) as temporary:
        source = Path(temporary) / "originals"
        stage_originals(args.repo, item, qualification, source)
        paths = {
            row["path"]: source.joinpath(*relative_path(row["path"]).parts)
            for row in qualification["files"]
        }
        originals = {key: path.read_bytes() for key, path in paths.items()}
        expected = {name: cpython_facts(data, name) for name, data in originals.items()}
        require(
            sum(map(len, expected.values())) == item["declarations"], "native denominator changed"
        )
        base = [str(args.executable), "--cache=off", "--no-gitignore"]
        raw_metadata = run_to_file(
            args.raw_dir, "metadata.json", [*base, "--extract=graph", "--format=json", str(source)]
        )
        metadata = strict_json(raw_metadata)
        validate_graph_shape(metadata, "document", "metadata.json")
        require(verify_document(metadata) is True, "metadata graph is incomplete")
        qualify_report(args.raw_dir, base, source, metadata, originals)
        result["metadata_sha256"] = hashlib.sha256(raw_metadata).hexdigest()
        result["report_sha256"] = file_hash(args.raw_dir / "report.json")
        for mode in ("complete", "source-capped"):
            limits = limits_for(item)
            if mode == "source-capped":
                limits["source_bytes"] = CAP
            directory = args.raw_dir / mode
            try:
                observed = graph_mode(
                    directory,
                    base,
                    source,
                    metadata,
                    originals,
                    expected,
                    limits,
                    args.probe,
                    row_bytes,
                )
            except (KeyError, OSError, TypeError, ValueError, subprocess.SubprocessError) as error:
                observed = {
                    "exact": False,
                    "mismatches": [{"error": str(error)}],
                    "raw_sha256": {path.name: file_hash(path) for path in directory.glob("*")},
                }
            result["modes"][mode] = observed
        require(
            all(path.read_bytes() == originals[name] for name, path in paths.items()),
            "original changed",
        )

    require(
        file_hash(args.executable) == executable_sha256 and file_hash(args.probe) == probe_sha256,
        "an executable changed during qualification",
    )
    require(file_hash(args.rust_writer_receipt) == writer_sha256, "Rust writer receipt changed")
    require(git("rev-parse", "HEAD") == result["candidate_commit"], "source commit changed")
    result["source_clean"] &= not git("status", "--porcelain", "--untracked-files=normal")
    result["exact"] = result["source_clean"] and all(
        row["exact"] for row in result["modes"].values()
    )
    write_text_atomic(args.output, json.dumps(result, indent=2) + "\n", encoding="utf-8")
    return 0 if result["exact"] else 2


if __name__ == "__main__":
    raise SystemExit(main())

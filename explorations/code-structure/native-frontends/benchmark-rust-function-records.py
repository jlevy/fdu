"""Benchmark the Syn and rust-analyzer function-record adapters on pinned Rust sources.

The rust-analyzer workload includes rustfmt syntax admission, complete syntax-tree
JSON transport, and the oracle's validation and projection. Each workload includes
one or more subprocesses per file.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import platform
import resource
import sys
from pathlib import Path
from time import perf_counter_ns

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import compare_rust_corpus as corpus
import compare_rust_native_candidate as candidate
import test_rust_function_records as reference


def file_sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def cpu_times():
    own = resource.getrusage(resource.RUSAGE_SELF)
    children = resource.getrusage(resource.RUSAGE_CHILDREN)
    return {
        "user_cpu_ns": round((own.ru_utime + children.ru_utime) * 1e9),
        "system_cpu_ns": round((own.ru_stime + children.ru_stime) * 1e9),
    }


def process_peaks(host_os):
    unit_bytes = 1 if host_os == "Darwin" else 1024
    own_peak = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    child_peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    return {
        "driver_peak_rss_bytes": own_peak * unit_bytes,
        "largest_child_peak_rss_bytes": child_peak * unit_bytes,
    }


def replay(rows, repos, extract, syntax_guard=None):
    timings = {"input_read_ns": 0, "syntax_guard_ns": 0, "extract_ns": 0}
    outputs = []
    cpu_before = cpu_times()
    start = perf_counter_ns()
    for row in rows:
        begin = perf_counter_ns()
        source = corpus.git(repos[row["corpus"]], "cat-file", "blob", row["git_blob"])
        loaded = perf_counter_ns()
        if syntax_guard is not None:
            syntax_guard(source)
        admitted = perf_counter_ns()
        records = extract(source)
        extracted = perf_counter_ns()
        timings["input_read_ns"] += loaded - begin
        if syntax_guard is not None:
            timings["syntax_guard_ns"] += admitted - loaded
        timings["extract_ns"] += extracted - admitted
        outputs.append((source, records))
    timings["wall_ns"] = perf_counter_ns() - start
    timings.update({key: after - cpu_before[key] for key, after in cpu_times().items()})

    # Keep digest and exactness checks outside the timed arm, including all zero-fact files.
    for row, (source, records) in zip(rows, outputs, strict=True):
        identity = f"{row['corpus']}:{row['path']}"
        corpus.require(
            len(source) == row["bytes"]
            and hashlib.sha256(source).hexdigest() == row["sha256"],
            f"Git source changed: {identity}",
        )
        corpus.require(
            corpus.digest(records) == corpus.digest(row["records"]),
            f"Function records differ from the pinned reference: {identity}",
        )
    return timings


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--candidate", type=Path, required=True, help="Existing optimized Syn probe"
    )
    parser.add_argument("--rust-analyzer", type=Path, required=True)
    parser.add_argument("--rustfmt", type=Path, required=True)
    parser.add_argument("--native-receipt", type=Path, required=True)
    parser.add_argument(
        "--repo", type=Path, default=Path.cwd(), help="Existing FDU Git checkout"
    )
    parser.add_argument(
        "--eza-repo", type=Path, required=True, help="Existing eza Git checkout"
    )
    parser.add_argument("--rounds", type=int, default=12)
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("rounds must be positive")
    host_os = platform.system()
    if host_os not in {"Darwin", "Linux"}:
        parser.error("resource accounting supports macOS and Linux")

    reference_bytes = args.native_receipt.read_bytes()
    receipt = json.loads(reference_bytes)
    rows = candidate.validate_reference(receipt)
    pins_path = ROOT / "fixtures/rust-native/admission.expected.json"
    pins = json.loads(pins_path.read_bytes())
    for tool in ("rust_analyzer", "rustfmt"):
        corpus.require(receipt[tool] == pins[tool], f"Reference {tool} version differs")
    tools = {
        name: getattr(args, name).resolve(strict=True)
        for name in ("candidate", "rust_analyzer", "rustfmt")
    }
    tool_hashes = {name: file_sha256(path) for name, path in tools.items()}
    oracle = corpus.native_module()
    oracle.verify_rust_analyzer(tools["rust_analyzer"], pins)
    oracle.verify_version(tools["rustfmt"], pins["rustfmt"])

    repos = {"fdu-core": args.repo, "eza-src": args.eza_repo}
    inventory = []
    for label, commit, prefix in candidate.CORPORA:
        corpus.require(
            corpus.revision(repos[label], commit) == commit, "Pinned commit unavailable"
        )
        inventory.extend(
            (label, commit, path, blob)
            for path, blob in corpus.entries(repos[label], commit, prefix)
        )
    corpus.require(
        inventory
        == [
            (row["corpus"], row["commit"], row["path"], row["git_blob"]) for row in rows
        ],
        "Git inventory differs from the pinned reference",
    )

    def syn_records(source):
        records, refusal = candidate.invoke(tools["candidate"], source)
        corpus.require(records is not None, f"Syn refused qualified input: {refusal}")
        return records

    def native_records(source):
        tree = oracle.native_tree(tools["rust_analyzer"], source)
        return reference.project(tree, source, oracle)

    def syntax_guard(source):
        oracle.syntax_guard(tools["rustfmt"], source)

    arms = {
        "syn": (syn_records, None),
        "rust_analyzer": (native_records, syntax_guard),
    }
    # An untimed warmup verifies both adapters before any sample can be reported.
    for extract, guard in arms.values():
        replay(rows, repos, extract, guard)
    pairs = []
    for index in range(args.rounds):
        order = list(arms) if index % 2 == 0 else list(reversed(arms))
        timings = {arm: replay(rows, repos, *arms[arm]) for arm in order}
        pairs.append({"order": order, "timings": timings})

    corpus.require(
        tool_hashes == {name: file_sha256(path) for name, path in tools.items()},
        "Benchmark executable changed during the replay",
    )
    report = {
        "schema": 1,
        "projection": "rust-source-function-envelopes-v1",
        "scope": "paired end-to-end adapter workloads with transport and validation",
        "cache_regime": "one whole-corpus warmup per arm; no filesystem cache eviction",
        "host": {
            "os": host_os,
            "architecture": platform.machine(),
            "release": platform.release(),
            "python": platform.python_version(),
        },
        "workloads": {
            "syn": (
                "Git blob reads, one Syn probe process per file, function JSON output and decoding"
            ),
            "rust_analyzer": (
                "Git blob reads, rustfmt syntax guard, rust-analyzer full syntax-tree JSON "
                "subprocess and decoding, Python validation and projection"
            ),
        },
        "corpora": [
            {"name": name, "commit": commit, "prefix": prefix}
            for name, commit, prefix in candidate.CORPORA
        ],
        "files": len(rows),
        "bytes": sum(row["bytes"] for row in rows),
        "records": sum(len(row["records"]) for row in rows),
        "input_sha256": receipt["input_sha256"],
        "facts_sha256": receipt["facts_sha256"],
        "qualification_sha256": hashlib.sha256(reference_bytes).hexdigest(),
        "benchmark_sha256": file_sha256(Path(__file__)),
        "adapter_sha256": {
            path.name: file_sha256(path)
            for path in (
                Path(corpus.__file__),
                Path(candidate.__file__),
                Path(reference.__file__),
                Path(oracle.__file__),
                pins_path,
            )
        },
        "executables_sha256": tool_hashes,
        "rust_analyzer_version": receipt["rust_analyzer"],
        "rustfmt_version": receipt["rustfmt"],
        "peak_rss_over_entire_run": process_peaks(host_os),
        "pairs": pairs,
    }
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()

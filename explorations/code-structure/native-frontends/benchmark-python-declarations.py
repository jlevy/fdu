"""Pair Ruff and CPython declaration adapters on a registered original-file corpus.

Each timed arm starts one worker, sends every preloaded original through bounded
JSON frames, decodes every reply, and shuts the worker down. These are adapter
workloads, including process startup and transport, rather than parser-core timings.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import resource
import selectors
import struct
import subprocess
import sys
import time
from importlib import import_module
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
sys.path.insert(0, str(HERE))
corpus = import_module("compare_python_corpus")
protocol = import_module("supervise-worker")
benchmark = import_module("benchmark-corpus")
DEADLINE_SECONDS = 30


def require(condition, message):
    if not condition:
        raise ValueError(message)


def file_sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def canonical(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode("utf-8")


def qualified_cohort(receipt):
    retained = import_module("compare_retained_python_corpus")
    for name, cohort in retained.COHORTS.items():
        if receipt.get("source_commit") == cohort["commit"]:
            retained.check_receipt(receipt, cohort)
            return name, cohort, benchmark.qualified_files(receipt)
    raise ValueError("qualification is not a registered Python declaration cohort")


def load_sources(repo, receipt, cohort, files):
    commit = receipt["source_commit"]
    revision = subprocess.check_output(
        ["git", "-C", str(repo), "rev-parse", "--verify", f"{commit}^{{commit}}"], text=True
    ).strip()
    require(revision == commit, "registered source commit is unavailable")
    inventory = sorted(corpus.entries(repo, commit, cohort["roots"]), key=lambda row: row["path"])
    require(
        inventory
        == [{"path": row["path"], "git_blob": row["git_blob"]} for row in receipt["files"]],
        "Git inventory differs from the complete qualified corpus",
    )
    sources = []
    with subprocess.Popen(
        ["git", "-C", str(repo), "cat-file", "--batch"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as git:
        for row, (name, length, digest, _) in zip(receipt["files"], files, strict=True):
            source = corpus.read_blob(git, row["git_blob"])
            require(
                (len(source), hashlib.sha256(source).hexdigest()) == (length, digest),
                f"Git source differs from the qualification: {name}",
            )
            sources.append((name, source))
        git.stdin.close()
        require(git.wait() == 0, "Git source read failed")
    return sources


def reference_records(sources, files):
    expected = []
    for (name, source), (_, _, _, count) in zip(sources, files, strict=True):
        records, error, native_count = corpus.native(source, name)
        require(error is None, f"CPython refused qualified input {name}: {error}")
        require(native_count == count, f"qualified declaration denominator changed: {name}")
        expected.append(canonical(records))
    return expected


def read_message(stream, limit):
    header = stream.read(4)
    if not header:
        return None
    require(len(header) == 4, "incomplete worker frame header")
    length = struct.unpack(">I", header)[0]
    require(0 < length <= limit, "worker frame exceeds the bound")
    payload = stream.read(length)
    require(len(payload) == length, "incomplete worker frame payload")
    return json.loads(
        payload.decode("utf-8"),
        object_pairs_hook=protocol.unique_json_object,
        parse_constant=protocol.reject_json_constant,
    )


def oracle_worker(input_stream, output_stream):
    while (request := read_message(input_stream, protocol.REQUEST_BYTES)) is not None:
        require(
            isinstance(request, dict)
            and set(request) == {"id", "sourceName", "source"}
            and type(request["id"]) is int
            and 0 <= request["id"] <= 0xFFFFFFFF
            and isinstance(request["sourceName"], str)
            and isinstance(request["source"], str),
            "invalid oracle worker request",
        )
        records, error, _ = corpus.native(request["source"].encode("utf-8"), request["sourceName"])
        response = {"status": "complete", "id": request["id"], "payload": records}
        if error is not None:
            response = {
                "status": "error",
                "id": request["id"],
                "error": {"code": "source_refused", "message": str(error)},
            }
        encoded = canonical(response)
        require(len(encoded) <= protocol.RESPONSE_BYTES, "oracle response exceeds the frame bound")
        output_stream.write(struct.pack(">I", len(encoded)))
        output_stream.write(encoded)
        output_stream.flush()


def exchange(process, request_id, name, source):
    encoded = canonical({"id": request_id, "sourceName": name, "source": source.decode("utf-8")})
    require(
        len(encoded) <= protocol.REQUEST_BYTES,
        f"qualified source exceeds the frame bound: {name}",
    )
    deadline = time.monotonic() + DEADLINE_SECONDS
    with selectors.DefaultSelector() as selector:
        protocol.write_frame(
            selector, process.stdin.fileno(), struct.pack(">I", len(encoded)) + encoded, deadline
        )
        descriptor = process.stdout.fileno()
        selector.register(descriptor, selectors.EVENT_READ)
        length = struct.unpack(">I", protocol.read_exact(selector, descriptor, 4, deadline))[0]
        require(0 < length <= protocol.RESPONSE_BYTES, "worker response exceeds the frame bound")
        payload = protocol.read_exact(selector, descriptor, length, deadline)
    response = json.loads(
        payload.decode("utf-8"),
        object_pairs_hook=protocol.unique_json_object,
        parse_constant=protocol.reject_json_constant,
    )
    require(
        isinstance(response, dict)
        and set(response) == {"status", "id", "payload"}
        and type(response["id"]) is int
        and response["id"] == request_id
        and response["status"] == "complete"
        and isinstance(response["payload"], list),
        f"worker did not return a complete correlated declaration response: {name}",
    )
    return response["payload"], len(encoded) + 4, length + 4


def cpu_times():
    result = {}
    for label, who in (("driver", resource.RUSAGE_SELF), ("child", resource.RUSAGE_CHILDREN)):
        usage = resource.getrusage(who)
        result[f"{label}_user_cpu_ns"] = round(usage.ru_utime * 1e9)
        result[f"{label}_system_cpu_ns"] = round(usage.ru_stime * 1e9)
    return result


def replay(command, sources, expected):
    outputs = []
    request_bytes = response_bytes = 0
    before = cpu_times()
    started = time.perf_counter_ns()
    process = subprocess.Popen(
        command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, bufsize=0
    )
    try:
        os.set_blocking(process.stdin.fileno(), False)
        os.set_blocking(process.stdout.fileno(), False)
        for request_id, (name, source) in enumerate(sources):
            records, sent, received = exchange(process, request_id, name, source)
            outputs.append(records)
            request_bytes += sent
            response_bytes += received
        process.stdin.close()
        with selectors.DefaultSelector() as selector:
            descriptor = process.stdout.fileno()
            selector.register(descriptor, selectors.EVENT_READ)
            protocol.wait_ready(selector, time.monotonic() + DEADLINE_SECONDS)
            require(not os.read(descriptor, 1), "worker emitted trailing output")
        require(process.wait(timeout=DEADLINE_SECONDS) == 0, "worker exited unsuccessfully")
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        process.stdin.close()
        process.stdout.close()
    timing = {"wall_ns": time.perf_counter_ns() - started}
    timing.update({key: value - before[key] for key, value in cpu_times().items()})
    for kind in ("user", "system"):
        timing[f"{kind}_cpu_ns"] = timing[f"driver_{kind}_cpu_ns"] + timing[f"child_{kind}_cpu_ns"]

    # Exactness and canonicalization are deliberately outside both timed arms.
    require(len(outputs) == len(expected), "worker omitted qualified files")
    for (name, _), observed, wanted in zip(sources, outputs, expected, strict=True):
        require(canonical(observed) == wanted, f"ordered declarations differ from CPython: {name}")
    timing.update(request_bytes=request_bytes, response_bytes=response_bytes)
    return timing


def main():
    if sys.argv[1:] == ["--oracle-worker"]:
        require(
            __debug__
            and sys.implementation.name == "cpython"
            and sys.version_info[:3] == (3, 12, 13),
            "the oracle worker requires CPython 3.12.13 without optimization",
        )
        oracle_worker(sys.stdin.buffer, sys.stdout.buffer)
        return
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--candidate", type=Path, required=True, help="Existing optimized Ruff python-probe"
    )
    parser.add_argument(
        "--repo", type=Path, required=True, help="Existing matching corpus Git checkout"
    )
    parser.add_argument(
        "--qualification", type=Path, required=True, help="Complete exact declaration receipt"
    )
    parser.add_argument("--rounds", type=int, default=12)
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("rounds must be positive")
    if not __debug__ or sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        parser.error("this benchmark requires CPython 3.12.13 without optimization")
    host_os = platform.system()
    if host_os not in {"Darwin", "Linux"}:
        parser.error("CPU accounting supports macOS and Linux")

    qualification_bytes = args.qualification.read_bytes()
    receipt = json.loads(qualification_bytes)
    name, cohort, files = qualified_cohort(receipt)
    executables = {
        "ruff": args.candidate.resolve(strict=True),
        "cpython": Path(sys.executable).resolve(strict=True),
    }
    executable_hashes = {key: file_sha256(path) for key, path in executables.items()}
    require(
        executable_hashes["ruff"] == receipt["candidate_executable_sha256"],
        "replay exactness with the same benchmark executable first",
    )
    adapters = [
        Path(__file__),
        Path(corpus.__file__),
        Path(protocol.__file__),
        Path(benchmark.__file__),
        HERE.parent / "compare_retained_python_corpus.py",
        HERE.parent / "compare_python_native_candidate.py",
    ]
    adapter_hashes = {path.name: file_sha256(path) for path in adapters}
    sources = load_sources(args.repo.resolve(strict=True), receipt, cohort, files)
    expected = reference_records(sources, files)
    arms = {
        "ruff": [str(executables["ruff"]), "--worker"],
        "cpython": [
            str(executables["cpython"]),
            "-I",
            "-B",
            str(Path(__file__).resolve()),
            "--oracle-worker",
        ],
    }
    warmups = {arm: replay(command, sources, expected) for arm, command in arms.items()}
    pairs = []
    for index in range(args.rounds):
        order = list(arms) if index % 2 == 0 else list(reversed(arms))
        pairs.append(
            {
                "order": order,
                "timings": {arm: replay(arms[arm], sources, expected) for arm in order},
            }
        )
    require(
        executable_hashes == {key: file_sha256(path) for key, path in executables.items()},
        "benchmark executable changed during replay",
    )
    require(
        adapter_hashes == {path.name: file_sha256(path) for path in adapters},
        "benchmark adapter changed during replay",
    )
    facts = [
        [path, json.loads(records)] for (path, _), records in zip(sources, expected, strict=True)
    ]
    report = {
        "schema": 1,
        "projection": receipt["projection"],
        "scope": "paired end-to-end worker adapter workloads, not parser-core timings",
        "timed_boundary": (
            "one process per corpus replay: startup, source UTF-8 decoding and request JSON "
            "encoding, framed IPC, parsing and full declaration projection, response JSON "
            "encoding and decoding, EOF shutdown and wait"
        ),
        "outside_timed_boundary": (
            "Git reads, source digest validation, independent reference generation, full "
            "ordered-record comparison, executable and adapter hashing"
        ),
        "startup_accounting": (
            "worker startup and CPython imports are included in each arm; "
            "no startup or transport subtraction"
        ),
        "cache_regime": (
            "preloaded original Git blobs; one whole-corpus warmup per arm; "
            "no filesystem cache eviction"
        ),
        "cpu_accounting": (
            "per-arm RUSAGE_SELF and reaped RUSAGE_CHILDREN deltas; "
            "user/system totals include driver and worker"
        ),
        "host": {
            "os": host_os,
            "architecture": platform.machine(),
            "release": platform.release(),
            "python": platform.python_version(),
        },
        "oracle": receipt["oracle"],
        "corpus": {"name": name, "commit": cohort["commit"], "roots": cohort["roots"]},
        "files": len(files),
        "bytes": sum(length for _, length, _, _ in files),
        "declarations": sum(count for _, _, _, count in files),
        "source_manifest_sha256": receipt["source_manifest_sha256"],
        "input_sha256": hashlib.sha256(canonical(files)).hexdigest(),
        "facts_sha256": hashlib.sha256(canonical(facts)).hexdigest(),
        "qualification_sha256": hashlib.sha256(qualification_bytes).hexdigest(),
        "executables_sha256": executable_hashes,
        "adapter_sha256": adapter_hashes,
        "warmups_per_arm": 1,
        "warmups": warmups,
        "pairs": pairs,
    }
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()

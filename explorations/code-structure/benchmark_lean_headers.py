"""Measure the qualified Lean header replay and native batch adapter as commands."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import re
import resource
import subprocess
import sys
import tempfile
import time
from importlib import import_module
from pathlib import Path

from test_lean_native_oracle import (
    ADAPTER,
    CORPUS_DIGEST,
    CORPUS_IMPORTS,
    FIXTURE,
    SCANNER_TEST,
    compare_header,
    invoke,
    pinned_header_sources,
    release_source_root,
    require,
    scanner_rows,
)

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
write_text_atomic = import_module("atomic_write").write_text_atomic


def cpu_times():
    own = resource.getrusage(resource.RUSAGE_SELF)
    children = resource.getrusage(resource.RUSAGE_CHILDREN)
    return (own.ru_utime + children.ru_utime, own.ru_stime + children.ru_stime)


def measure(run):
    user_before, system_before = cpu_times()
    begin = time.perf_counter_ns()
    output = run()
    wall_ns = time.perf_counter_ns() - begin
    user_after, system_after = cpu_times()
    return output, {
        "wall_ns": wall_ns,
        "user_cpu_ns": round((user_after - user_before) * 1_000_000_000),
        "system_cpu_ns": round((system_after - system_before) * 1_000_000_000),
        "serialized_bytes": len(output),
    }


def compare_outputs(native, scanner, sources):
    require(list(scanner) == list(sources), "Scanner changed file inventory or order")
    require(
        [row["file"] for row in native] == list(sources),
        "Lean changed file inventory or order",
    )
    matched = 0
    for row, source in zip(native, sources.values(), strict=True):
        result = compare_header(row, scanner[row["file"]], source)
        require(result["status"] in {"exact_header", "complete_source"}, str(result))
        matched += result["matched"]
    require(matched == CORPUS_IMPORTS, "Incomplete native import denominator")


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def benchmark(lean, scanner, fdu_commit, work, rounds):
    host = platform.system()
    require(host in {"Darwin", "Linux"}, "RSS measurement supports macOS and Linux")
    require(re.fullmatch(r"[0-9a-f]{40}", fdu_commit), "Pass the full FDU build commit")
    tools = {
        "lean": lean,
        "adapter": ADAPTER,
        "fdu": scanner,
        "benchmark": Path(__file__),
        "oracle": Path(__file__).with_name("test_lean_native_oracle.py"),
    }
    hashes = {name: sha256(path) for name, path in tools.items()}
    fixture = json.loads(FIXTURE.read_bytes())
    for flag, key in (
        ("--short-version", "lean_version"),
        ("--githash", "lean_commit"),
    ):
        result = invoke(lean, flag)
        require(
            result.returncode == 0
            and not result.stderr
            and result.stdout.decode().strip() == fixture[key],
            f"Lean pin mismatch: {flag}",
        )
    root = release_source_root(lean)
    sources = pinned_header_sources(root)
    with tempfile.TemporaryDirectory(dir=work, prefix="lean-header-benchmark-") as directory:
        manifest = Path(directory) / "manifest.txt"
        replay = Path(directory) / "scanner.tsv"
        write_text_atomic(manifest, "\n".join(sources) + "\n")
        env = {
            **os.environ,
            "FDU_LEAN_CORPUS_ROOT": str(root),
            "FDU_LEAN_CORPUS_MANIFEST": str(manifest),
            "FDU_LEAN_CORPUS_OUTPUT": str(replay),
        }
        env.pop("FDU_LEAN_BENCHMARK_SINGLE_SCHEDULE", None)

        def run_scanner(*, single_schedule):
            replay.unlink(missing_ok=True)
            options = dict(env)
            if single_schedule:
                options["FDU_LEAN_BENCHMARK_SINGLE_SCHEDULE"] = "1"
            result = subprocess.run(
                [scanner, "--ignored", "--exact", SCANNER_TEST, "--nocapture", "--test-threads=1"],
                env=options,
                check=True,
                timeout=60,
                capture_output=True,
            )
            observed_mode = b"fdu Lean header benchmark: one observing replay"
            require(
                (observed_mode in result.stderr.splitlines()) == single_schedule,
                "Test binary did not acknowledge the requested replay mode",
            )
            return replay.read_bytes()

        def run_lean():
            result = invoke(lean, "--run", str(ADAPTER), "header-corpus", *sources, cwd=root)
            require(
                result.returncode == 0 and not result.stderr,
                f"Lean failed: {result.stderr!r}",
            )
            return result.stdout

        native = run_lean()
        full_replay = run_scanner(single_schedule=False)
        compare_outputs(
            [json.loads(line) for line in native.splitlines()],
            scanner_rows(replay),
            sources,
        )
        single_replay = run_scanner(single_schedule=True)
        require(
            single_replay == full_replay,
            "Single replay differs from the qualified schedules",
        )
        arms = {
            "fdu": (lambda: run_scanner(single_schedule=True), single_replay),
            "lean": (run_lean, native),
        }
        pairs = []
        for index in range(rounds):
            order = list(arms) if index % 2 == 0 else list(reversed(arms))
            pair = {"order": order}
            for name in order:
                run, expected = arms[name]
                output, stats = measure(run)
                require(
                    output == expected,
                    f"Benchmark output changed: {name}, pair {index + 1}",
                )
                pair[name] = stats
            pairs.append(pair)
    require(pinned_header_sources(root) == sources, "Source changed during timing")
    require(hashes == {name: sha256(path) for name, path in tools.items()}, "Tool changed")
    child_rss = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    return {
        "schema": 1,
        "source_manifest_sha256": CORPUS_DIGEST,
        "source_commit": fixture["lean_commit"],
        "caller_attested_fdu_build_commit": fdu_commit,
        "python": platform.python_version(),
        "files": len(sources),
        "bytes": sum(map(len, sources.values())),
        "qualified_imports": CORPUS_IMPORTS,
        "host": {"os": host, "arch": platform.machine(), "release": platform.release()},
        "cache_regime": "warm command replay after a whole-corpus output check",
        "largest_child_peak_rss_bytes": child_rss * (1 if host == "Darwin" else 1024),
        "sha256": hashes,
        "cpu_scope": "Python driver and child processes within each timed arm",
        "scope": (
            "Warm command replay with identical header facts. The FDU classifier consumes full "
            "files with one observing sink and writes rows for the driver to read. Lean loads its "
            "adapter, parses the header prefix, and serializes header tree JSON to a pipe. "
            "Native normalization and parity checks run outside paired timing. "
            "No imported modules, body elaboration, or parser-only speed claim."
        ),
        "pairs": pairs,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lean", type=Path, required=True, help="pinned Lean release executable")
    parser.add_argument(
        "--fdu-test", type=Path, required=True, help="prebuilt optimized fdu-core test"
    )
    parser.add_argument(
        "--fdu-commit", required=True, help="Full source commit used to build --fdu-test"
    )
    parser.add_argument(
        "--work", type=Path, required=True, help="existing disposable scratch directory"
    )
    parser.add_argument("--rounds", type=int, default=12)
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("rounds must be positive")
    report = benchmark(
        args.lean.resolve(strict=True),
        args.fdu_test.resolve(strict=True),
        args.fdu_commit,
        args.work.resolve(strict=True),
        args.rounds,
    )
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()

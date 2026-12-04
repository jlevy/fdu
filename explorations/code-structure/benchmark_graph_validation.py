"""Time structural and graph-integrity validation on an existing FDU export."""

from __future__ import annotations

import argparse
import hashlib
import json
import platform
import resource
import statistics
import time
from importlib.metadata import version
from pathlib import Path

from graph_verify import reject_json_constant, verify_input
from jsonschema.validators import validator_for

SCHEMA = (
    Path(__file__).resolve().parents[2]
    / "docs/project/specs/active/schemas/graph-export.schema.json"
)


def validate_structure(path, format_name, validator):
    with path.open(encoding="utf-8") as source:
        if format_name == "json":
            validator.validate(json.load(source, parse_constant=reject_json_constant))
            return 1
        count = 0
        for line in source:
            validator.validate(json.loads(line, parse_constant=reject_json_constant))
            count += 1
        return count


def validate_graph(path, format_name):
    with path.open(encoding="utf-8") as source:
        return verify_input(source, format_name)


def fingerprint(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def measure(run):
    before = resource.getrusage(resource.RUSAGE_SELF)
    start = time.perf_counter_ns()
    outcome = run()
    wall = time.perf_counter_ns() - start
    after = resource.getrusage(resource.RUSAGE_SELF)
    return outcome, {
        "wall_ns": wall,
        "user_cpu_ns": round((after.ru_utime - before.ru_utime) * 1e9),
        "system_cpu_ns": round((after.ru_stime - before.ru_stime) * 1e9),
    }


def benchmark(path, format_name, rounds):
    if platform.system() not in {"Darwin", "Linux"}:
        raise ValueError("RSS measurement supports macOS and Linux")
    source_hash = fingerprint(path)
    schema_bytes = SCHEMA.read_bytes()
    schema = json.loads(schema_bytes)
    schema["$ref"] = "#/$defs/document" if format_name == "json" else "#/$defs/record"
    validator = validator_for(schema)(schema)
    arms = {
        "structural": lambda: validate_structure(path, format_name, validator),
        "integrity": lambda: validate_graph(path, format_name),
    }
    # Always qualify both arms, including EOF/summary checks, before timing.
    expected = {name: run() for name, run in arms.items()}
    pairs = []
    for index in range(rounds):
        order = list(arms) if index % 2 == 0 else list(reversed(arms))
        pair = {"order": order}
        for name in order:
            outcome, sample = measure(arms[name])
            if outcome != expected[name]:
                raise ValueError(f"{name} validation changed on pair {index + 1}")
            pair[name] = sample
        pairs.append(pair)
    if fingerprint(path) != source_hash:
        raise ValueError("Graph export changed during the benchmark")
    rss_scale = 1 if platform.system() == "Darwin" else 1024
    return {
        "schema": 1,
        "case": "warm_accepted_export_validation",
        "format": format_name,
        "bytes": path.stat().st_size,
        "structural_records": expected["structural"],
        "coverage_complete": expected["integrity"],
        "input_sha256": source_hash,
        "schema_sha256": hashlib.sha256(schema_bytes).hexdigest(),
        "graph_verifier_sha256": fingerprint(Path(__file__).with_name("graph_verify.py")),
        "jsonschema_version": version("jsonschema"),
        "benchmark_sha256": fingerprint(Path(__file__)),
        "python": platform.python_version(),
        "host": {
            "os": platform.system(),
            "arch": platform.machine(),
            "release": platform.release(),
        },
        "session_peak_rss_bytes": resource.getrusage(resource.RUSAGE_SELF).ru_maxrss * rss_scale,
        "median_wall_ns": {
            name: statistics.median(pair[name]["wall_ns"] for pair in pairs) for name in arms
        },
        "pairs": pairs,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("format", choices=("json", "jsonl"))
    parser.add_argument("path", type=Path)
    parser.add_argument("--rounds", type=int, default=12)
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("rounds must be positive")
    print(json.dumps(benchmark(args.path, args.format, args.rounds), indent=2))


if __name__ == "__main__":
    main()

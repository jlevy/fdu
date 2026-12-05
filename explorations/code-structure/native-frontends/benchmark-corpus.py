"""Measure an in-process parser on an already qualified original-file corpus."""

from __future__ import annotations

import argparse
import hashlib
import json
import platform
import resource
import subprocess
import sys
from pathlib import Path


def qualified_files(receipt):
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


def fnv1a64(data):
    result = 0xCBF29CE484222325
    for value in data:
        result = ((result ^ value) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{result:016x}"


def verify_bytes(root, files, *, checksum_loaded=False):
    checksums = []
    for name, bytes_expected, digest, _ in files:
        path = (root / name).resolve(strict=True)
        if Path(name).is_absolute() or not path.is_relative_to(root):
            raise ValueError(f"path outside benchmark corpus: {name}")
        data = path.read_bytes()
        if (len(data), hashlib.sha256(data).hexdigest()) != (bytes_expected, digest):
            raise ValueError(f"source differs from the qualified corpus: {name}")
        if checksum_loaded:
            checksums.append(fnv1a64(data))
    return checksums


def verify_parser_pair(report):
    if (
        report["schema"] != 1
        or report["scope"] != "native-syntax-parser-only"
        or report["oxc"] != "0.159.0"
        or report["swcNext"] != "0.7.0"
        or report["warmupPairs"] != 1
    ):
        raise ValueError("benchmark did not report the pinned parser pair")
    for index, pair in enumerate(report["pairs"]):
        expected = "oxc" if index % 2 == 0 else "swcNext"
        if pair["first"] != expected:
            raise ValueError("native parser pair order did not alternate")
        for backend in ("oxc", "swcNext"):
            stage = pair[backend]
            parse, complete = stage["parseNs"], stage["parseAndDropNs"]
            if type(parse) is not int or type(complete) is not int or not 0 < parse <= complete:
                raise ValueError(f"{backend} reported inconsistent native parser boundaries")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe", type=Path, required=True)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--qualification", type=Path, required=True)
    parser.add_argument("--rounds", type=int, default=15)
    parser.add_argument(
        "--parser-pair", action="store_true", help="measure the pinned Oxc and SWC Next parsers"
    )
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("rounds must be positive")
    target_os = platform.system()
    if target_os not in {"Darwin", "Linux"}:
        parser.error("RSS measurement supports macOS and Linux")
    root = args.source.resolve(strict=True)
    probe = args.probe.resolve(strict=True)
    qualification_bytes = args.qualification.read_bytes()
    qualification = json.loads(qualification_bytes)
    files = qualified_files(qualification)
    executable_sha256 = hashlib.sha256(probe.read_bytes()).hexdigest()
    if "cases" in qualification:
        qualified_sha256 = qualification["candidate"]["executableSha256"]
        count_field = "entityCount"
    else:
        if args.parser_pair:
            parser.error("--parser-pair requires the JavaScript or TypeScript qualification")
        qualified_sha256 = qualification["candidate_executable_sha256"]
        count_field = "declarations"
    if executable_sha256 != qualified_sha256:
        raise ValueError("replay exactness with the same benchmark executable first")
    checksums = verify_bytes(root, files, checksum_loaded=True)

    mode = "--benchmark-parser-pair" if args.parser_pair else "--benchmark"
    result = subprocess.run(
        [probe, mode, str(args.rounds), "--", *(name for name, _, _, _ in files)],
        cwd=root,
        check=True,
        capture_output=True,
    )
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    report = json.loads(result.stdout)
    verify_bytes(root, files)
    if [(row["path"], row["bytes"]) for row in report["files"]] != [
        (name, length) for name, length, _, _ in files
    ]:
        raise ValueError("benchmark did not measure the complete qualified corpus")
    if (
        report["checksum"] != "fnv1a64"
        or [row["sourceChecksum"] for row in report["files"]] != checksums
    ):
        raise ValueError("benchmark loaded different bytes from the qualified corpus")
    if len(report["pairs"]) != args.rounds:
        raise ValueError("benchmark did not complete the requested pairs")
    if args.parser_pair:
        verify_parser_pair(report)
    elif [row[count_field] for row in report["files"]] != [count for _, _, _, count in files]:
        raise ValueError("benchmark projection differs from the qualified fact denominator")

    receipt = {
        "schema": 1,
        "source_manifest_sha256": qualification["source_manifest_sha256"]
        if "files" in qualification
        else qualification["sourceManifestSha256"],
        "qualification_sha256": hashlib.sha256(qualification_bytes).hexdigest(),
        "executable_sha256": executable_sha256,
        "host": {
            "os": target_os,
            "architecture": platform.machine(),
            "release": platform.release(),
        },
        "peak_process_rss_bytes": usage.ru_maxrss * (1024 if target_os == "Linux" else 1),
        "child_user_cpu_seconds": usage.ru_utime,
        "child_system_cpu_seconds": usage.ru_stime,
        "measurement": report,
    }
    json.dump(receipt, sys.stdout, indent=2)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()

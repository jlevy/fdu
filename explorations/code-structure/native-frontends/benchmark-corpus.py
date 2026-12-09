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



ENTITY_FIELDS = ("kind", "name", "start", "end", "owner")
ENTITY_PROJECTION = "js-ts-authored-entities-v1"


def qualified_entity_checksums(receipt, original, original_sha256, executable_sha256, files):
    if (
        type(receipt["schema"]) is not int
        or receipt["schema"] != 1
        or receipt["scope"] != "pinned-whole-file-entity-parity-only"
        or receipt["projection"] != ENTITY_PROJECTION
        or receipt["originalQualificationSha256"] != original_sha256
        or receipt["sourceManifestSha256"] != original["sourceManifestSha256"]
        or receipt["language"] != original["language"]
        or receipt["oracle"] != {"name": "typescript", "version": "5.9.3"}
        or receipt["candidate"] != {
            "executableSha256": executable_sha256, "oxc": "0.159.0", "swcNext": "0.7.0",
        }
    ):
        raise ValueError("entity qualification does not bind this original inventory and probe")
    expected_summary = {
        "files": len(files),
        "exactFiles": len(files),
        "disagreements": 0,
        "entities": sum(count for _, _, _, count in files),
        "zeroEntityFiles": sum(count == 0 for _, _, _, count in files),
    }
    summary = receipt["summary"]
    if (
        summary != expected_summary
        or any(type(value) is not int for value in summary.values())
        or len(receipt["files"]) != len(files)
    ):
        raise ValueError("the complete exact entity denominator is required")

    checksums = []
    for row, (path, size, digest, count) in zip(receipt["files"], files, strict=True):
        entities = row.get("entities")
        if (
            (row["source"], row["bytes"], row["sha256"]) != (path, size, digest)
            or row["expectedEntities"] != count
            or row["status"] != "exact"
            or not isinstance(entities, list)
            or len(entities) != count
        ):
            raise ValueError(f"missing exact qualified records for {path}")
        fields = []
        previous_end = 0
        for entity in entities:
            if (
                not isinstance(entity, dict)
                or set(entity) != set(ENTITY_FIELDS)
                or not isinstance(entity["kind"], str)
                or not isinstance(entity["name"], str)
                or type(entity["start"]) is not int
                or type(entity["end"]) is not int
                or not previous_end <= entity["start"] < entity["end"] <= size
            ):
                raise ValueError(f"invalid ordered entity ranges for {path}")
            previous_end = entity["end"]
            fields.append({key: entity[key] for key in ENTITY_FIELDS})
        starts = {row["start"] for row in fields}
        for entity in fields:
            owner = entity["owner"]
            if owner is not None and (
                type(owner) is not int or owner not in starts or owner == entity["start"]
            ):
                raise ValueError(f"invalid qualified entity owner for {path}")
        encoded = json.dumps({"entities": fields}, ensure_ascii=False, separators=(",", ":"))
        checksums.append(fnv1a64(encoded.encode("utf-8")))
    return checksums


def verify_entity_pair(report, files, entity_checksums):
    if (
        type(report["schema"]) is not int
        or report["schema"] != 1
        or report["scope"] != "native-parse-and-authored-entities-instrument"
        or report["projection"] != ENTITY_PROJECTION
        or report["claimGrade"] is not False
        or report["oxc"] != "0.159.0"
        or report["swcNext"] != "0.7.0"
        or report["warmupPairs"] != 1
    ):
        raise ValueError("benchmark did not report the pinned exploratory entity pair")
    if [(row["entityCount"], row["entityChecksum"]) for row in report["files"]] != [
        (file[3], checksum) for file, checksum in zip(files, entity_checksums, strict=True)
    ]:
        raise ValueError("benchmark ordered entities differ from the independent qualification")

    for index, pair in enumerate(report["pairs"]):
        expected = "oxc" if index % 2 == 0 else "swcNext"
        if pair["first"] != expected:
            raise ValueError("native entity pair order did not alternate")
        for backend in ("oxc", "swcNext"):
            timing = pair[backend]
            parse = timing["parseNs"]
            project = timing["parseAndEntitiesNs"]
            completed = timing["parseAndEntitiesAndAstDropNs"]
            if (
                not all(type(value) is int for value in (parse, project, completed))
                or not 0 < parse <= project <= completed
            ):
                raise ValueError(f"{backend} reported inconsistent entity timing boundaries")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe", type=Path, required=True)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--qualification", type=Path, required=True)
    parser.add_argument("--rounds", type=int, default=15)
    mode_options = parser.add_mutually_exclusive_group()
    mode_options.add_argument(
        "--parser-pair", action="store_true", help="measure the pinned Oxc and SWC Next parsers"
    )
    mode_options.add_argument(
        "--entity-pair-qualification", type=Path,
        help="independent, exact SWC/Oxc/TypeScript entity receipt for the same original qualification",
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
        if args.parser_pair or args.entity_pair_qualification:
            parser.error("paired native modes require a JavaScript or TypeScript qualification")
        qualified_sha256 = qualification["candidate_executable_sha256"]
        count_field = "declarations"
    if executable_sha256 != qualified_sha256:
        raise ValueError("replay exactness with the same benchmark executable first")
    checksums = verify_bytes(root, files, checksum_loaded=True)

    qualification_sha256 = hashlib.sha256(qualification_bytes).hexdigest()
    mode = "--benchmark-parser-pair" if args.parser_pair else "--benchmark"
    pair_qualification_bytes = None
    if args.entity_pair_qualification:
        pair_qualification_bytes = args.entity_pair_qualification.read_bytes()
        entity_checksums = qualified_entity_checksums(
            json.loads(pair_qualification_bytes), qualification, qualification_sha256,
            executable_sha256, files,
        )
        mode = "--benchmark-entity-pair"
    result = subprocess.run(
        [probe, mode, str(args.rounds), "--", *(name for name, _, _, _ in files)],
        cwd=root,
        check=True,
        capture_output=True,
    )
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    report = json.loads(result.stdout)
    verify_bytes(root, files)
    if hashlib.sha256(probe.read_bytes()).hexdigest() != executable_sha256:
        raise ValueError("benchmark executable changed during the run")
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
    elif pair_qualification_bytes is not None:
        verify_entity_pair(report, files, entity_checksums)
    elif [row[count_field] for row in report["files"]] != [count for _, _, _, count in files]:
        raise ValueError("benchmark projection differs from the qualified fact denominator")

    receipt = {
        "schema": 1,
        "source_manifest_sha256": qualification["source_manifest_sha256"]
        if "files" in qualification
        else qualification["sourceManifestSha256"],
        "qualification_sha256": qualification_sha256,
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
    if pair_qualification_bytes is not None:
        receipt["entity_pair_qualification_sha256"] = hashlib.sha256(
            pair_qualification_bytes
        ).hexdigest()
        receipt["evidence_class"] = "exploratory-only"
        receipt["resource_scope"] = (
            "whole child process including both backends, preflight, verification and warmup"
        )
    json.dump(receipt, sys.stdout, indent=2)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()

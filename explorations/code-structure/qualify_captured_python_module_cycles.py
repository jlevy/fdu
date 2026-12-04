"""Qualify the captured Python source graph by independent mutual reachability."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from qualify_captured_python_module_inventory import (
    COHORTS,
    canonical,
    digest,
    expected_sources,
    git_manifest,
    qualify_stream,
    strict_json,
    verify_capture,
    write_text_atomic,
)


def reachable(root, adjacency):
    seen = {root}
    pending = [root]
    while pending:
        adjacent = adjacency[pending.pop()] - seen
        seen.update(adjacent)
        pending.extend(adjacent)
    return seen


def mutual_components(vertices, edges):
    """Intersect forward and reverse reachability for each unclassified name."""
    forward = {name: set() for name in vertices}
    reverse = {name: set() for name in vertices}
    for source, target in edges:
        forward[source].add(target)
        reverse[target].add(source)

    result = []
    unseen = set(vertices)
    while unseen:
        root = min(unseen)
        members = sorted(reachable(root, forward) & reachable(root, reverse))
        unseen.difference_update(members)
        result.append(
            {"members": members, "cyclic": len(members) > 1 or root in forward[root]}
        )
    return result


def identity(row):
    return row["name"], row["file_key"]


def incomplete_lookup(lookup):
    if lookup["exclusion"] == "star":
        return True
    choice = lookup["choice"]
    return choice is not None and (
        choice["outcome"] == "unsupported"
        or (
            choice["outcome"] == "missing_local"
            and lookup["role"] != "possible_from_member"
        )
    )


def lookup_targets(lookup):
    destination = lookup["destination"]
    if destination is not None and destination["file_key"] is not None:
        yield identity(destination)
    for initializer in lookup["ordered_prerequisites"]:
        if initializer["role"] == "prerequisite":
            yield identity(initializer)


def project_cycles(sources):
    """Project static source witnesses from independently qualified occurrence rows."""
    coverage = {}
    primary, conditional = set(), set()
    occurrences = edge_witnesses = 0
    for row in sources.values():
        importer = row["importer"]
        source = None
        if importer["coverage"] == "qualified":
            source = identity(importer)
            coverage[source] = (
                "incomplete"
                if any(incomplete_lookup(lookup) for lookup in row["lookups"])
                else "qualified"
            )
        for lookup in row["lookups"]:
            occurrences += 1
            if source is None:
                continue
            edges = conditional if lookup["role"] == "possible_from_member" else primary
            for target in lookup_targets(lookup):
                coverage.setdefault(target, "unavailable")
                edge_witnesses += 1
                edges.add((source, target))

    keys = sorted(coverage)
    indices = {key: index for index, key in enumerate(keys)}

    def relation(edges):
        pairs = sorted((indices[source], indices[target]) for source, target in edges)
        return {
            "edges": [list(pair) for pair in pairs],
            "components": mutual_components(range(len(keys)), pairs),
        }

    return {
        "vertices": [
            {"name": name, "file_key": key, "coverage": coverage[name, key]}
            for name, key in keys
        ],
        "occurrences": occurrences,
        "edge_witnesses": edge_witnesses,
        "primary": relation(primary),
        "possible": relation(primary | conditional),
    }


def qualify_cycle_stream(raw, manifest, sources):
    """Attest the complete prerequisite stream before comparing the cycle graph."""
    if not raw.endswith(b"\n"):
        raise ValueError("cycle runner output must end with a complete newline")
    parts = raw[:-1].rsplit(b"\n", 2)
    if len(parts) != 3:
        raise ValueError("cycle runner output must include occurrences, graph and summary")
    prerequisite_rows, graph_row, summary = parts
    report = qualify_stream(
        prerequisite_rows + b"\n" + summary + b"\n",
        manifest,
        sources,
        module_prerequisites=True,
    )
    graph = project_cycles(sources)
    expected = {"record": "cycles", "graph": graph}
    actual = strict_json(graph_row.decode("utf-8", errors="strict"))
    if canonical(actual) != canonical(expected):
        raise ValueError("independent module cycle projection mismatch")
    return report | {"graph": graph}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cohort", choices=COHORTS, required=True)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--capture-root", type=Path, required=True)
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--runner-output", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        parser.error("qualification requires pinned CPython 3.12.13")

    manifest, _ = git_manifest(args.repo, COHORTS[args.cohort])
    manifest_bytes = args.manifest.read_bytes()
    if canonical(strict_json(manifest_bytes)) != canonical(manifest):
        raise ValueError(
            "staging manifest differs from independently pinned Git originals"
        )
    sources = expected_sources(args.capture_root, manifest, module_prerequisites=True)
    raw = args.runner_output.read_bytes()
    report = qualify_cycle_stream(raw, manifest, sources)
    verify_capture(args.capture_root, manifest)
    report.update(
        {
            "schema": "fdu-captured-python-module-cycle-qualification/1",
            "cohort": args.cohort,
            "commit": manifest["commit"],
            "leaf_manifest_sha256": manifest["leaf_manifest_sha256"],
            "capture_manifest_sha256": digest(manifest_bytes),
            "runner_output_sha256": digest(raw),
            "oracle": "CPython 3.12.13 FileFinder/resolve_name and mutual reachability",
        }
    )
    write_text_atomic(args.output, json.dumps(report, indent=2) + "\n")
    print(canonical(report))


if __name__ == "__main__":
    main()

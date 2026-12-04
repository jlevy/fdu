"""Qualify authored imported-base targets without assessing runtime availability.

The reference reads pinned original bytes and uses CPython's compiler and source
finder. Source-cycle vertices supply context only: neither cyclic membership nor
source-closure coverage can prove that an import succeeds at runtime.
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import Counter
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_python_imported_class_links import compiler_projection
from qualify_captured_python_module_cycles import (
    identity,
    project_cycles,
    qualify_cycle_stream,
)
from qualify_captured_python_module_inventory import (
    COHORTS,
    canonical,
    digest,
    expected_sources,
    file_key,
    git_manifest,
    source_choice,
    source_module_name,
    strict_json,
    verify_capture,
    write_text_atomic,
)


def import_witness(base, row, choice):
    """Join the written base alias to its original top-level from statement."""
    aliases = []
    for lookup in row["lookups"]:
        alias = lookup["alias"]
        if (
            lookup["role"] == "possible_from_member"
            and lookup["owner"] is None
            and alias is not None
            and alias[0] == base["member"]
            and (alias[1] or alias[0]) == base["binding"]
            and alias[2:] == base["import_span"]
            and lookup["requested_module"] == base["module"]
            and lookup["level"] == base["level"]
        ):
            aliases.append(lookup)
    if len(aliases) != 1:
        raise ValueError("base does not have one original top-level import alias witness")
    [alias] = aliases
    modules = [
        lookup
        for lookup in row["lookups"]
        if lookup["role"] == "from_module"
        and lookup["owner"] is None
        and lookup["statement_span"] == alias["statement_span"]
        and lookup["requested_module"] == base["module"]
        and lookup["level"] == base["level"]
    ]
    if len(modules) != 1 or canonical(modules[0]["choice"]) != canonical(choice):
        raise ValueError("base module choice differs from original from-module witness")


def project_authored_base_targets(originals, import_root, sources, graph, lookup):
    """Project every original base, joining only exact canonical source identities."""
    import_root = PurePosixPath(import_root)
    if originals.keys() != sources.keys():
        raise ValueError("base originals and complete prerequisite sources differ")
    projections = {
        path: compiler_projection(source, PurePosixPath(path)) for path, source in originals.items()
    }
    vertices = {identity(vertex): index for index, vertex in enumerate(graph["vertices"])}
    if len(vertices) != len(graph["vertices"]):
        raise ValueError("repeated source-cycle identity")
    files = []
    for path, projection in projections.items():
        original = PurePosixPath(path)
        relative = original.relative_to(import_root)
        row = sources[path]
        importer = row["importer"]
        if importer["file_key"] != file_key(original):
            raise ValueError("importer file key differs from authoritative original path")
        bases = []
        for base in projection["bases"]:
            if base["outcome"] != "import":
                bases.append(base)
                continue
            module = source_module_name(relative, base["module"], base["level"])
            choice = lookup(module)
            import_witness(base, row, choice)
            result = base | {
                "module_choice": choice,
                "target": None,
                "cycle_context": None,
            }
            target_path = (
                (import_root / choice["target"]).as_posix()
                if choice["outcome"] == "source"
                else None
            )
            target_row = sources.get(target_path)
            if importer["coverage"] != "qualified":
                outcome = "unqualified_importer"
            elif choice["outcome"] != "source":
                outcome = choice["outcome"]
            elif target_path == path:
                outcome = "self_import"
            elif target_path not in projections:
                outcome = "unavailable_source"
            elif (
                target_row["importer"]["coverage"] != "qualified"
                or target_row["importer"]["name"] != module
                or target_row["importer"]["file_key"] != file_key(PurePosixPath(target_path))
            ):
                outcome = "unqualified_target_identity"
            elif base["member"] not in projections[target_path]["classes"]:
                outcome = "no_unique_source_class"
            else:
                outcome = "linked"
                key = file_key(PurePosixPath(target_path))
                result["target"] = {
                    "module_name": module,
                    "file": target_path,
                    "file_key": key,
                    "class_start": projections[target_path]["classes"][base["member"]],
                }
                source_index = vertices.get(identity(importer))
                target_index = vertices.get((module, key))
                if source_index is None or target_index is None:
                    raise ValueError("qualified target is absent from complete cycle context")
                if [source_index, target_index] not in graph["primary"]["edges"]:
                    raise ValueError("qualified target lacks its primary source-module edge")
                result["cycle_context"] = {
                    "source_vertex": source_index,
                    "target_vertex": target_index,
                }
            result["outcome"] = outcome
            bases.append(result)
        files.append(
            {
                "file": path,
                "importer": importer,
                "classes": projection["classes"],
                "bases": bases,
            }
        )
    return {
        "record": "authored_base_targets",
        "semantics": "authored_declaration",
        "runtime_availability": "unassessed",
        "files": files,
    }


def expected_targets(capture_root, manifest, sources, graph):
    root = verify_capture(capture_root, manifest)
    import_root = PurePosixPath(manifest["import_root"])
    originals = {
        (import_root / entry["path"]).as_posix(): (root / entry["path"]).read_bytes()
        for entry in manifest["entries"]
        if entry["kind"] == "file" and entry["path"].endswith(".py")
    }
    result = project_authored_base_targets(
        originals,
        import_root,
        sources,
        graph,
        lambda module: source_choice(module, root),
    )
    verify_capture(capture_root, manifest)
    return result


def qualify_authored_base_target_stream(raw, manifest, sources, projection):
    """Require complete native prerequisite, authored-target and cycle equality."""
    if not raw.endswith(b"\n"):
        raise ValueError("authored-target runner output must end with a complete newline")
    parts = raw[:-1].rsplit(b"\n", 3)
    if len(parts) != 4:
        raise ValueError("runner must include sources, authored targets, cycles and summary")
    occurrences, authored, cycles, summary = parts
    report = qualify_cycle_stream(
        occurrences + b"\n" + cycles + b"\n" + summary + b"\n", manifest, sources
    )
    actual = strict_json(authored.decode("utf-8", errors="strict"))
    if canonical(actual) != canonical(projection):
        raise ValueError("independent original-byte authored base target mismatch")
    return report


def projection_summary(projection):
    outcomes = Counter(base["outcome"] for file in projection["files"] for base in file["bases"])
    return {
        "files": len(projection["files"]),
        "bases": sum(outcomes.values()),
        "declared_targets": sum(len(file["classes"]) for file in projection["files"]),
        "outcomes": dict(sorted(outcomes.items())),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["reference", "qualify"])
    parser.add_argument("--cohort", choices=COHORTS, required=True)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--capture-root", type=Path, required=True)
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--runner-output", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if not __debug__ or sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        parser.error("qualification requires CPython 3.12.13 without optimization")
    if (args.action == "qualify") != (args.runner_output is not None):
        parser.error("only qualify requires --runner-output")
    inputs = [args.manifest]
    if args.runner_output is not None:
        inputs.append(args.runner_output)
    if any(args.output.resolve() == path.resolve() for path in inputs):
        parser.error("qualification output must differ from its inputs")

    manifest, _ = git_manifest(args.repo, COHORTS[args.cohort])
    manifest_bytes = args.manifest.read_bytes()
    if canonical(strict_json(manifest_bytes)) != canonical(manifest):
        raise ValueError("staging manifest differs from independently pinned Git originals")
    sources = expected_sources(args.capture_root, manifest, module_prerequisites=True)
    graph = project_cycles(sources)
    projection = expected_targets(args.capture_root, manifest, sources, graph)
    report = {
        "schema": "fdu-captured-python-authored-base-target-qualification/1",
        "cohort": args.cohort,
        "commit": manifest["commit"],
        "leaf_manifest_sha256": manifest["leaf_manifest_sha256"],
        "capture_manifest_sha256": digest(manifest_bytes),
        "oracle": "CPython 3.12.13 AST, compiler lookup, FileFinder and mutual reachability",
        "native_exact": args.action == "qualify",
        "summary": projection_summary(projection),
        "authored_base_targets": projection,
        "graph": graph,
    }
    if args.action == "qualify":
        raw = args.runner_output.read_bytes()
        report["capture_qualification"] = qualify_authored_base_target_stream(
            raw, manifest, sources, projection
        )
        report["runner_output_sha256"] = digest(raw)
    verify_capture(args.capture_root, manifest)
    write_text_atomic(args.output, json.dumps(report, indent=2) + "\n")
    print(canonical({"native_exact": report["native_exact"], **report["summary"]}))


if __name__ == "__main__":
    main()

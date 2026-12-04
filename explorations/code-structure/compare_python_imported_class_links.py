"""Compare direct Python from-import class links against original source files."""

from __future__ import annotations

import argparse
import ast
import hashlib
import json
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from atomic_write import write_text_atomic
from collect_python_binding_oracle import original_base_evidence
from collect_python_module_class_links import ModuleScope
from compare_python_source_resolution import (
    absolute_for_package,
    directories,
    inventory_target,
    materialize,
    native_relative_name,
    python_target,
    source_inventory,
)


def compiler_projection(source, path):
    filename = path.as_posix()
    bases = original_base_evidence(source, filename, None)["bases"]
    scope = ModuleScope(source, filename)
    imports = {}
    for statement in scope.tree.body:
        if not isinstance(statement, ast.ImportFrom) or (
            statement.level == 0 and statement.module == "__future__"
        ):
            continue
        for alias in statement.names:
            if alias.name != "*":
                imports[alias.asname or alias.name] = (statement, alias)

    rows = []
    for base in bases:
        owner = base["class_start"]
        row = {
            "class_start": owner,
            "base_ordinal": base["base_ordinal"],
            "span": base["base_span"],
        }
        rejection = scope.rejection(base)
        if rejection is not None:
            rows.append({**row, "outcome": rejection})
            continue
        name = base["authored_name"]
        import_ = imports.get(name)
        if import_ is None or scope.span(import_[1])[0] >= owner:
            rows.append({**row, "outcome": "no_prior_import"})
            continue
        statement, alias = import_
        rows.append(
            {
                **row,
                "outcome": "import",
                "binding": name,
                "member": alias.name,
                "module": statement.module,
                "level": statement.level,
                "import_span": scope.span(alias),
            }
        )
    return {
        "classes": {
            name: offset
            for name, offset in scope.classes.items()
            if not scope.opaque(name)
        },
        "bases": rows,
    }


def candidate_projection(candidate, source, path):
    run = subprocess.run(
        [candidate, "--imported-class-links", "--stdin"],
        input=source,
        capture_output=True,
        check=False,
        timeout=30,
    )
    if run.returncode:
        raise ValueError(
            f"{path}: candidate refused source ({run.returncode}): "
            + run.stderr.decode("utf-8", errors="replace")
        )
    return json.loads(run.stdout)


def resolution(name, path, member, projections, lookup):
    if not name:
        return {"outcome": "invalid_relative"}
    status, target = lookup(name)
    result = {"module_name": name}
    if status != "source":
        return {**result, "outcome": status}
    result["target_path"] = target
    target_path = PurePosixPath(target)
    if target_path == path:
        return {**result, "outcome": "self_import"}
    offset = projections[target_path]["classes"].get(member)
    if offset is None:
        return {**result, "outcome": "no_unique_source_class"}
    return {**result, "outcome": "linked", "target_class_start": offset}


def resolve_bases(projection, path, projections, absolute_name, lookup):
    resolved = []
    for base in projection["bases"]:
        if base["outcome"] != "import":
            resolved.append(base)
            continue
        level = base["level"]
        module = base["module"] or ""
        name = absolute_name(path.parent.parts, level, module) if level else module
        resolved.append(
            {**base, **resolution(name, path, base["member"], projections, lookup)}
        )
    return resolved


def compare_inventory(candidate, sources, inventory, source_tree):
    oracle = {
        path: compiler_projection(source, path) for path, source in sources.items()
    }
    observed = {
        path: candidate_projection(candidate, source, path)
        for path, source in sources.items()
    }
    dirs = directories(inventory)
    outcomes = Counter()
    mismatched_files = 0
    files = []
    for path, source in sources.items():
        expected = resolve_bases(
            oracle[path],
            path,
            oracle,
            native_relative_name,
            lambda name: python_target(name, source_tree),
        )
        actual = resolve_bases(
            observed[path],
            path,
            observed,
            absolute_for_package,
            lambda name: inventory_target(name, inventory, dirs),
        )
        outcomes.update(row["outcome"] for row in expected)
        file = {
            "path": path.as_posix(),
            "git_blob": inventory[path],
            "source_sha256": hashlib.sha256(source).hexdigest(),
            "classes": oracle[path]["classes"],
            "bases": expected,
        }
        if observed[path] != oracle[path] or actual != expected:
            mismatched_files += 1
            file["candidate_mismatch"] = {**observed[path], "resolved_bases": actual}
        files.append(file)
    return files, {
        "files": len(files),
        "bases": sum(outcomes.values()),
        "declared_targets": sum(len(file["classes"]) for file in files),
        "mismatched_files": mismatched_files,
        "outcomes": outcomes,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True, type=Path)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--import-root", required=True, type=PurePosixPath)
    parser.add_argument("--inventory-prefix", required=True, type=PurePosixPath)
    parser.add_argument("--source-manifest-sha256", required=True)
    parser.add_argument("--candidate", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    if (
        not __debug__
        or sys.implementation.name != "cpython"
        or sys.version_info[:3] != (3, 12, 13)
    ):
        parser.error("this comparison requires CPython 3.12.13 without optimization")
    revision, inventory = source_inventory(
        args.repo, args.commit, args.import_root, args.inventory_prefix
    )
    manifest = hashlib.sha256(
        "".join(
            f"{blob}\t{path.as_posix()}\n" for path, blob in sorted(inventory.items())
        ).encode()
    ).hexdigest()
    if manifest != args.source_manifest_sha256:
        parser.error(f"source manifest differs: {manifest}")
    candidate = args.candidate.resolve(strict=True)
    digest = hashlib.sha256(candidate.read_bytes()).hexdigest()
    with tempfile.TemporaryDirectory(prefix="fdu-python-imports-") as temporary:
        root = Path(temporary)
        sources = materialize(args.repo, root, inventory)
        files, summary = compare_inventory(candidate, sources, inventory, root)
    if hashlib.sha256(candidate.read_bytes()).hexdigest() != digest:
        raise ValueError("candidate executable changed during the comparison")
    receipt = {
        "projection": "python-imported-module-class-links",
        "oracle": "CPython 3.12.13 AST, compiler lookup, and FileFinder",
        "source_commit": revision,
        "source_manifest_sha256": manifest,
        "candidate_executable_sha256": digest,
        "summary": summary,
        "files": files,
    }
    write_text_atomic(args.output, json.dumps(receipt, indent=2) + "\n")
    print(json.dumps(summary, sort_keys=True))
    return int(summary["mismatched_files"] > 0 or not summary["outcomes"]["linked"])


if __name__ == "__main__":
    raise SystemExit(main())

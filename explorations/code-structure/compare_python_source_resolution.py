"""Qualify static Python source-module targets without importing project code."""

from __future__ import annotations

import argparse
import ast
import hashlib
import importlib.machinery
import importlib.util
import json
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from atomic_write import write_text_atomic
from compare_python_corpus import read_blob


def source_inventory(repo, commit, source_root, prefix):
    revision = subprocess.check_output(
        ["git", "-C", str(repo), "rev-parse", f"{commit}^{{commit}}"], text=True
    ).strip()
    command = ["git", "-C", str(repo), "ls-tree", "-r", "-z", revision, "--", prefix]
    inventory = {}
    for row in subprocess.check_output(command).split(b"\0"):
        if not row:
            continue
        fields, name = row.split(b"\t", 1)
        mode, kind, blob = fields.decode("ascii").split()
        original = PurePosixPath(name.decode("utf-8"))
        if kind != "blob" or mode not in {"100644", "100755"}:
            raise ValueError(f"inventory contains a nonregular entry: {original}")
        relative = original.relative_to(source_root)
        if original.is_absolute() or ".." in original.parts or relative in inventory:
            raise ValueError(f"invalid or duplicate inventory path: {original}")
        if relative.suffix in {".so", ".pyd"}:
            raise ValueError(
                f"compiled module is outside this source-only comparison: {original}"
            )
        inventory[relative] = blob
    if not inventory:
        raise ValueError("source inventory is empty")
    return revision, inventory


def directories(files):
    return {parent for path in files for parent in path.parents}


def inventory_target(name, files, dirs):
    """Resolve against an admitted path table, independent of the native filesystem."""
    parent = PurePosixPath()
    parts = name.split(".")
    for position, component in enumerate(parts):
        directory = parent / component
        package = directory / "__init__.py"
        module = directory.with_suffix(".py")
        final = position == len(parts) - 1
        if package in files:
            if final:
                return "source", package.as_posix()
        elif module in files:
            return ("source", module.as_posix()) if final else ("not_package", None)
        elif directory in dirs:
            if final:
                return "namespace", directory.as_posix()
        else:
            return ("external" if position == 0 else "missing_local"), None
        parent = directory
    raise ValueError("expected a nonempty module name")


def python_target(name, source_tree):
    """Use the pinned CPython file finder without loading or executing a source file."""
    parts = name.split(".")
    directory = source_tree
    for position, part in enumerate(parts):
        finder = importlib.machinery.FileFinder(
            str(directory), (importlib.machinery.SourceFileLoader, [".py"])
        )
        spec = finder.find_spec(part)
        if spec is None:
            return ("external" if position == 0 else "missing_local"), None
        if position == len(parts) - 1:
            if spec.origin is None:
                [namespace] = spec.submodule_search_locations
                return "namespace", Path(namespace).relative_to(source_tree).as_posix()
            return "source", Path(spec.origin).relative_to(source_tree).as_posix()
        if spec.submodule_search_locations is None:
            return "not_package", None
        [directory] = map(Path, spec.submodule_search_locations)
    raise ValueError("expected a nonempty module name")


def absolute_for_package(package, level, module):
    """Map relative syntax to a name using retained importer package components."""
    if level > len(package):
        return None
    prefix = package[: len(package) - level + 1]
    return ".".join([*prefix, *module.split(".")]) if module else ".".join(prefix)


def import_queries(source, relative):
    # The same authored requests feed both *target* algorithms. Authored syntax already
    # has a separate Ruff versus CPython gate.
    tree = ast.parse(source, filename=relative.as_posix())
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                yield alias.lineno, alias.col_offset, "import", 0, alias.name
        elif isinstance(node, ast.ImportFrom):
            if node.module == "__future__" and node.level == 0:
                continue
            if node.module is not None:
                # Imported members may be supplied dynamically. Only the explicit module
                # part is a lookup under this contract.
                yield (
                    node.lineno,
                    node.col_offset,
                    "from-module",
                    node.level,
                    node.module,
                )
            else:
                for alias in node.names:
                    if alias.name == "*":
                        yield (
                            alias.lineno,
                            alias.col_offset,
                            "from-module",
                            node.level,
                            "",
                        )
                    else:
                        yield (
                            alias.lineno,
                            alias.col_offset,
                            "submodule-candidate",
                            node.level,
                            alias.name,
                        )


def native_relative_name(package, level, text):
    try:
        return importlib.util.resolve_name("." * level + text, ".".join(package))
    except ImportError:
        return None


def lookup_query(query, relative, files, dirs, source_tree):
    line, column, kind, level, text = query
    package = relative.parent.parts
    name = absolute_for_package(package, level, text) if level else text
    native_name = native_relative_name(package, level, text) if level else text
    match = name == native_name
    candidate = (
        inventory_target(name, files, dirs) if name else ("invalid_relative", None)
    )
    reference = (
        python_target(native_name, source_tree)
        if native_name
        else ("invalid_relative", None)
    )
    stub_target = None
    if candidate[0] == "missing_local" and match and name:
        # Explicit graph evidence, outside runtime target parity. A source stub can
        # represent a missing built extension; it does not prove runtime admission.
        stub = PurePosixPath(*name.split(".")).with_suffix(".pyi")
        if stub in files:
            stub_target = stub.as_posix()
    return {
        "line": line,
        "column": column,
        "written_kind": kind,
        "level": level,
        "text": text,
        "module": name,
        "native_module": native_name,
        "candidate": candidate,
        "reference": reference,
        "exact": match and candidate == reference,
        "stub_target": stub_target,
    }


def materialize(repo, source_tree, inventory):
    # Keep the original package directory structure, including directories whose files
    # produce no source module. Additional non-source bytes do not affect FileFinder.
    for directory in directories(inventory):
        (source_tree / directory).mkdir(parents=True, exist_ok=True)
    source_files = {}
    with subprocess.Popen(
        ["git", "-C", str(repo), "cat-file", "--batch"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as git:
        for relative, blob in sorted(inventory.items()):
            if relative.suffix != ".py":
                continue
            # FileFinder only uses names and entry kinds. Create an empty exclusive
            # marker, and parse the actual verified Git blob for the authored query.
            (source_tree / relative).touch(exist_ok=False)
            source_files[relative] = read_blob(git, blob)
        git.stdin.close()
        if git.wait() != 0:
            raise RuntimeError("Git source read failed")
    return source_files


def compare_corpus(repo, inventory, source_tree):
    dirs = directories(inventory)
    sources = materialize(repo, source_tree, inventory)
    cases = []
    outcomes = Counter()
    mismatches = []
    for path, contents in sources.items():
        rows = [
            lookup_query(query, path, inventory, dirs, source_tree)
            for query in sorted(import_queries(contents, path))
        ]
        outcomes.update(row["reference"][0] for row in rows)
        for row in rows:
            if not row["exact"]:
                mismatches.append({"path": path.as_posix(), **row})
        cases.append(
            {"path": path.as_posix(), "git_blob": inventory[path], "queries": rows}
        )
    return cases, outcomes, mismatches


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True, type=Path)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--import-root", required=True, type=PurePosixPath)
    parser.add_argument("--inventory-prefix", required=True, type=PurePosixPath)
    parser.add_argument("--source-manifest-sha256")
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
    inventory_digest = hashlib.sha256(
        "".join(
            f"{blob}\t{path.as_posix()}\n" for path, blob in sorted(inventory.items())
        ).encode()
    ).hexdigest()
    if args.source_manifest_sha256 and args.source_manifest_sha256 != inventory_digest:
        parser.error(f"source manifest differs: {inventory_digest}")
    with tempfile.TemporaryDirectory(prefix="fdu-python-module-oracle-") as directory:
        cases, outcomes, mismatches = compare_corpus(
            args.repo, inventory, Path(directory)
        )
    summary = {
        "source_files": len(cases),
        "module_queries": sum(outcomes.values()),
        "exact_queries": sum(outcomes.values()) - len(mismatches),
        "outcomes": outcomes,
        "stub_targets": sum(
            row["stub_target"] is not None for case in cases for row in case["queries"]
        ),
    }
    receipt = {
        "projection": "python-source-module-targets-v1",
        "oracle": "CPython 3.12.13 FileFinder and resolve_name",
        "source_commit": revision,
        "import_root": args.import_root.as_posix(),
        "inventory_prefix": args.inventory_prefix.as_posix(),
        "source_manifest_sha256": inventory_digest,
        "summary": summary,
        "mismatches": mismatches,
        "files": cases,
    }
    write_text_atomic(args.output, json.dumps(receipt, indent=2) + "\n")
    print(
        json.dumps(
            {"source_manifest_sha256": inventory_digest, **summary}, sort_keys=True
        )
    )
    return int(bool(mismatches) or outcomes["source"] == 0)


if __name__ == "__main__":
    raise SystemExit(main())

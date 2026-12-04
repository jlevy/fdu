"""Qualify private retained import-module lookups on one complete captured root.

The stage command materializes pinned Git metadata, original regular Python bytes,
and symbolic links. Other regular files are empty markers: their names and kinds,
not their payloads, affect this source-only lookup. The qualifier re-derives that
manifest from Git and checks the capture before and after the independent CPython
projection. FileFinder never loads a module or executes any project source.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.machinery
import importlib.util
import json
import os
import stat
import subprocess
import sys
from collections import Counter
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from atomic_write import write_bytes_atomic, write_text_atomic
from compare_python_imported_class_links import compiler_projection
from compare_python_native_candidate import native_syntax_records

COHORTS = {
    "fdu": {
        "commit": "f400fc843e329301ba5c3e252a4afa2762ec5427",
        "import_root": "crates/fdu-py/python",
        "leaf_manifest_sha256": "9e81224e9c8dcd82e7682abe0df27f56b02e31bf91b7c9c2c3479772c3f6de2d",
        "source_files": 4,
    },
    "metabrowser": {
        "commit": "0047ed0abd7037421d2295b3165a7b24de5b912f",
        "import_root": "src",
        "leaf_manifest_sha256": "4df2c4c0f3b65a089b65193a0de651d494f51e0e83b7fe1e661c9b5375d2f45c",
        "source_files": 269,
    },
}


def canonical(value):
    return json.dumps(value, sort_keys=True, ensure_ascii=True, separators=(",", ":"))


def digest(data):
    return hashlib.sha256(data).hexdigest()


def strict_json(text):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError(f"duplicate JSON key: {key}")
            result[key] = value
        return result

    def invalid_constant(value):
        raise ValueError(f"nonfinite JSON value: {value}")

    return json.loads(text, object_pairs_hook=unique, parse_constant=invalid_constant)


def require_path(text, *, root=False):
    if not isinstance(text, str) or (not text and not root):
        raise ValueError("expected a nonempty relative POSIX path")
    if text == "" and root:
        return PurePosixPath()
    path = PurePosixPath(text)
    if (
        path.is_absolute()
        or path.as_posix() != text
        or any(part in {"", ".", ".."} for part in text.split("/"))
        or "\\" in text
        or any(ord(character) < 32 for character in text)
    ):
        raise ValueError(f"unsupported capture path: {text!r}")
    text.encode("utf-8", errors="strict")
    return path


def git_manifest(repo, pin):
    """Bind a complete Git subtree, including non-Python and symbolic leaves."""
    root = require_path(pin["import_root"])
    commit = subprocess.check_output(
        ["git", "-C", str(repo), "rev-parse", f"{pin['commit']}^{{commit}}"], text=True
    ).strip()
    if commit != pin["commit"]:
        raise ValueError("Git revision does not match the immutable source pin")
    raw = subprocess.check_output(
        ["git", "-C", str(repo), "ls-tree", "-r", "-t", "-z", commit, "--", str(root)]
    )
    entries = {}
    for item in raw.split(b"\0"):
        if not item:
            continue
        header, encoded = item.split(b"\t", 1)
        mode, kind, blob = header.decode("ascii").split()
        original = require_path(encoded.decode("utf-8", errors="strict"))
        if original in root.parents and (mode, kind) == ("040000", "tree"):
            continue
        relative = original.relative_to(root)
        name = "" if relative == PurePosixPath() else relative.as_posix()
        require_path(name, root=True)
        if name in entries:
            raise ValueError(f"duplicate Git path: {name}")
        if (mode, kind) == ("040000", "tree"):
            entry_kind = "directory"
        elif kind == "blob" and mode in {"100644", "100755"}:
            entry_kind = "file"
        elif (mode, kind) == ("120000", "blob"):
            entry_kind = "symlink"
        else:
            raise ValueError(f"unsupported Git entry {mode} {kind}: {name}")
        entries[name] = {
            "path": name,
            "kind": entry_kind,
            "git_mode": mode,
            "git_blob": blob,
        }
    if entries.get("", {}).get("kind") != "directory":
        raise ValueError("pinned import root is not a Git directory")
    for name in entries:
        if name:
            parent = PurePosixPath(name).parent
            key = "" if parent == PurePosixPath() else parent.as_posix()
            if entries.get(key, {}).get("kind") != "directory":
                raise ValueError(f"missing directory parent: {name}")
    leaves = [
        entry for _, entry in sorted(entries.items()) if entry["kind"] != "directory"
    ]
    leaf_digest = digest(
        "".join(f"{e['git_blob']}\t{e['path']}\n" for e in leaves).encode()
    )
    if leaf_digest != pin["leaf_manifest_sha256"]:
        raise ValueError("complete original Git leaf manifest changed")
    payloads = {}
    with subprocess.Popen(
        ["git", "-C", str(repo), "cat-file", "--batch"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as process:
        for entry in leaves:
            blob = entry["git_blob"]
            process.stdin.write(blob.encode("ascii") + b"\n")
            process.stdin.flush()
            returned, kind, length = process.stdout.readline().split()
            body = process.stdout.read(int(length))
            separator = process.stdout.read(1)
            actual = hashlib.sha1(
                f"blob {len(body)}\0".encode() + body, usedforsecurity=False
            ).hexdigest()
            if (
                returned.decode("ascii") != blob
                or kind != b"blob"
                or len(body) != int(length)
                or separator != b"\n"
                or actual != blob
            ):
                raise ValueError(
                    f"Git original blob verification failed: {entry['path']}"
                )
            entry["original_bytes"] = len(body)
            entry["original_sha256"] = digest(body)
            is_source = entry["kind"] == "file" and entry["path"].endswith(".py")
            if entry["kind"] == "symlink":
                # Preserve raw target bytes; neither metadata checks nor source lookup
                # may follow this link, even if it points to another admitted file.
                if b"\0" in body or not body:
                    raise ValueError("invalid symbolic-link payload")
                payloads[entry["path"]] = body
            elif is_source:
                payloads[entry["path"]] = body
            else:
                payloads[entry["path"]] = b""
            entry["staged_sha256"] = digest(payloads[entry["path"]])
            entry["staged_bytes"] = len(payloads[entry["path"]])
        process.stdin.close()
        if process.wait():
            raise ValueError("Git blob reader failed")
    source_count = sum(
        e["kind"] == "file" and e["path"].endswith(".py") for e in leaves
    )
    if source_count != pin["source_files"]:
        raise ValueError("complete original Python source count changed")
    return {
        "schema": "fdu-captured-python-module-inventory/1",
        **pin,
        "counts": {"python_files": source_count, "metadata_entries": len(entries)},
        "entries": [entry for _, entry in sorted(entries.items())],
    }, payloads


def metadata_on_disk(root):
    """Use lstat throughout: a symlink never contributes children or source bytes."""
    result = {}

    def visit(path, relative):
        mode = path.lstat().st_mode
        kind = (
            "symlink"
            if stat.S_ISLNK(mode)
            else "directory"
            if stat.S_ISDIR(mode)
            else "file"
            if stat.S_ISREG(mode)
            else "other"
        )
        result[relative] = kind
        if kind == "directory":
            for child in sorted(path.iterdir()):
                name = child.name if relative == "" else f"{relative}/{child.name}"
                require_path(name)
                visit(child, name)

    visit(root, "")
    return result


def capture_import_root(capture_root, import_root):
    root = Path(capture_root)
    if not stat.S_ISDIR(root.lstat().st_mode):
        raise ValueError("capture root must be a real directory")
    for part in require_path(import_root).parts:
        root /= part
        if not stat.S_ISDIR(root.lstat().st_mode):
            raise ValueError("import root ancestors must be real directories")
    return root


def verify_capture(capture_root, manifest):
    root = capture_import_root(capture_root, manifest["import_root"])
    expected = {entry["path"]: entry["kind"] for entry in manifest["entries"]}
    if metadata_on_disk(root) != expected:
        raise ValueError("captured metadata differs from complete pinned Git inventory")
    for entry in manifest["entries"]:
        if entry["kind"] == "directory":
            continue
        path = root / entry["path"]
        body = (
            os.fsencode(os.readlink(path))
            if entry["kind"] == "symlink"
            else path.read_bytes()
        )
        if len(body) != entry["staged_bytes"] or digest(body) != entry["staged_sha256"]:
            raise ValueError(
                f"captured bytes differ from staged original/marker: {entry['path']}"
            )
    return root


def stage_capture(capture_root, manifest, payloads):
    capture_root = Path(capture_root)
    if capture_root.exists() or capture_root.is_symlink():
        raise ValueError("capture destination must be absent")
    capture_root.mkdir(parents=True)
    root = capture_root / manifest["import_root"]
    root.mkdir(parents=True)
    for entry in manifest["entries"]:
        path = root / entry["path"]
        if entry["kind"] == "directory":
            path.mkdir(exist_ok=True)
        elif entry["kind"] == "symlink":
            os.symlink(payloads[entry["path"]], os.fsencode(path))
        else:
            write_bytes_atomic(path, payloads[entry["path"]])
    verify_capture(capture_root, manifest)


def compiled_shadow(directory, stem):
    # This contract refuses native/bytecode loader candidates on every platform,
    # including ABI-tagged names. It does not pretend source-only FileFinder models
    # their execution or choose a platform's extension suffix ordering.
    return any(
        child.name.split(".", 1)[0] == stem
        and child.suffix in {".so", ".pyd", ".pyc"}
        and not stat.S_ISDIR(child.lstat().st_mode)
        for child in directory.iterdir()
    )


def native_target(name, root, *, initializers=None):
    """Apply explicit refusal bounds, then let CPython choose each source target."""
    root = Path(os.path.abspath(root))
    directory = root
    parts = name.split(".")
    if not name or any(not part.isidentifier() for part in parts):
        return "unsupported", None
    for position, part in enumerate(parts):
        children = {entry.name: entry for entry in directory.iterdir()}
        package = children.get(part)
        if package is not None and package.is_symlink():
            return "unsupported", None
        real_package = package is not None and package.is_dir()
        initializer = None
        if real_package:
            initializer = next(
                (child for child in package.iterdir() if child.name == "__init__.py"),
                None,
            )
            if (
                initializer is not None and initializer.is_symlink()
            ) or compiled_shadow(package, "__init__"):
                return "unsupported", None
        source_package = initializer is not None and initializer.is_file()
        module = children.get(f"{part}.py")
        if not source_package and (
            (module is not None and module.is_symlink())
            or compiled_shadow(directory, part)
        ):
            return "unsupported", None
        finder = importlib.machinery.FileFinder(
            str(directory), (importlib.machinery.SourceFileLoader, [".py"])
        )
        spec = finder.find_spec(part)
        final = position == len(parts) - 1
        if spec is not None and spec.origin is not None:
            expected_file = (
                initializer if spec.submodule_search_locations is not None else module
            )
            if expected_file is not None and Path(spec.origin) == expected_file:
                if source_package and initializers is not None:
                    initializers.append(expected_file.relative_to(root).as_posix())
                if final:
                    return "source", expected_file.relative_to(root).as_posix()
                if spec.submodule_search_locations is None:
                    return "not_package", None
                [directory] = map(Path, spec.submodule_search_locations)
                continue
            # FileFinder checks an initializer's path without consulting its
            # exact child spelling. On case-insensitive filesystems it can see
            # an alias the captured inventory cannot name. Restrict this case
            # to the recorded sibling source or namespace.
            if module is not None and module.is_file():
                return (
                    ("source", module.relative_to(root).as_posix())
                    if final
                    else ("not_package", None)
                )
        if spec is None or not real_package:
            return ("external" if position == 0 else "missing_local"), None
        if final:
            return "namespace", package.relative_to(root).as_posix()
        directory = package
    raise ValueError("empty module lookup")


def package_component(part):
    # Scope for synthesized directory components. Written module components
    # already come from the native parser and the independent CPython projection.
    return part.isascii() and part.isidentifier()


def source_module_name(relative, requested, level):
    package = relative.parent.parts
    if level and (
        level > len(package)
        or not all(
            package_component(part) for part in package[: len(package) - level + 1]
        )
    ):
        return None
    try:
        return importlib.util.resolve_name(
            "." * level + (requested or ""), ".".join(package)
        ) or None
    except (ImportError, ValueError):
        return None


def source_choice(module, root):
    initializers = []
    if module:
        outcome, target = native_target(module, root, initializers=initializers)
    else:
        outcome, target = "unsupported", None
    return {
        "module": module,
        "target": target,
        "outcome": outcome,
        "initializers": initializers,
    }


def expected_base_lookups(source, original, relative, root):
    lookups = []
    for base in compiler_projection(source, original)["bases"]:
        if base["outcome"] != "import":
            continue
        requested = base["module"]
        level = base["level"]
        module = source_module_name(relative, requested, level)
        lookups.append(
            {
                "class_start": base["class_start"],
                "base_ordinal": base["base_ordinal"],
                "level": level,
                "requested_module": requested,
                **source_choice(module, root),
            }
        )
    return lookups


def expected_written_lookups(source, original, relative, root):
    imports, error, _ = native_syntax_records(source, original.as_posix(), "imports")
    if error is not None:
        raise ValueError(f"{original}: CPython rejected source imports: {error}")
    lookups = []
    for kind, requested, level, owner, start, end, aliases in imports:
        anchor = {
            "statement_span": [start, end],
            "owner": owner,
            "requested_module": requested,
            "level": level,
        }
        if kind == "import":
            for alias in aliases:
                lookups.append(
                    anchor
                    | {
                        "role": "import_alias",
                        "alias": alias,
                        "choice": source_choice(alias[0], root),
                        "exclusion": None,
                    }
                )
            continue
        if kind != "from_import":
            raise ValueError(f"{original}: unknown written import kind: {kind}")

        module = source_module_name(relative, requested, level)
        choice = source_choice(module, root)
        lookups.append(
            anchor
            | {"role": "from_module", "alias": None, "choice": choice, "exclusion": None}
        )
        target = choice["target"]
        is_package = choice["outcome"] == "namespace" or (
            module and target == module.replace(".", "/") + "/__init__.py"
        )
        for alias in aliases:
            name = alias[0]
            member, exclusion = None, None
            if name == "*":
                exclusion = "star"
            elif is_package:
                member = source_choice(module + "." + name, root)
            else:
                exclusion = "unqualified_package"
            lookups.append(
                anchor
                | {
                    "role": "possible_from_member",
                    "alias": alias,
                    "choice": member,
                    "exclusion": exclusion,
                }
            )
    return lookups


def source_module_parts(relative):
    parent = relative.parent.parts
    if parent and relative.name == "__init__.py":
        return parent, "package"
    return (*parent, relative.stem), "module"


def file_key(original):
    return "f:r0:u:" + os.fsencode(Path(*original.parts)).hex()


def source_importer(original, relative, root):
    parts, kind = source_module_parts(relative)
    name = None
    coverage = "unsupported_name"
    if all(package_component(part) for part in parts):
        name = ".".join(parts)
        selected = native_target(name, root) == ("source", relative.as_posix())
        coverage = "qualified" if selected else "unselected"
    return {
        "name": name,
        "kind": kind,
        "file_key": file_key(original),
        "coverage": coverage,
    }


def lookup_destination(choice, import_root):
    outcome = choice["outcome"]
    if outcome not in {"source", "namespace"}:
        return None
    name = choice["module"]
    path = choice["target"]
    if outcome == "namespace":
        return {
            "name": name,
            "path": path,
            "kind": "namespace",
            "file_key": None,
            "identity": "canonical",
        }
    relative = PurePosixPath(path)
    parts, _ = source_module_parts(relative)
    return {
        "name": name,
        "path": path,
        "kind": (
            "package" if path == name.replace(".", "/") + "/__init__.py" else "module"
        ),
        "file_key": file_key(import_root / relative),
        "identity": "canonical" if name == ".".join(parts) else "alternate_source",
    }


def module_prerequisite_lookup(lookup, importer, import_root):
    choice = lookup["choice"]
    if choice is None:
        return lookup | {"destination": None, "ordered_prerequisites": []}
    ordered = []
    importer_name = importer["name"] if importer["coverage"] == "qualified" else None
    for path in choice["initializers"]:
        relative = PurePosixPath(path)
        name = ".".join(relative.parent.parts)
        already_introduced = importer_name is not None and (
            importer_name.startswith(name + ".")
            or (name == importer_name and importer["kind"] == "package")
        )
        ordered.append(
            {
                "name": name,
                "path": path,
                "file_key": file_key(import_root / relative),
                "role": (
                    "already_introduced_ancestor" if already_introduced else "prerequisite"
                ),
            }
        )
    return lookup | {
        "destination": lookup_destination(choice, import_root),
        "ordered_prerequisites": ordered,
    }


def expected_sources(
    capture_root, manifest, *, written_imports=False, module_prerequisites=False
):
    root = verify_capture(capture_root, manifest)
    expectation = (
        expected_written_lookups
        if written_imports or module_prerequisites
        else expected_base_lookups
    )
    import_root = PurePosixPath(manifest["import_root"])
    result = {}
    for entry in manifest["entries"]:
        relative = PurePosixPath(entry["path"])
        if entry["kind"] != "file" or relative.suffix != ".py":
            continue
        original = import_root / relative
        source = (root / relative).read_bytes()
        lookups = expectation(source, original, relative, root)
        row = {
            "record": "source",
            "file": original.as_posix(),
            "lookups": lookups,
        }
        if module_prerequisites:
            importer = source_importer(original, relative, root)
            row["importer"] = importer
            row["lookups"] = [
                module_prerequisite_lookup(lookup, importer, import_root)
                for lookup in lookups
            ]
        result[original.as_posix()] = row
    verify_capture(capture_root, manifest)
    return result


def qualify_stream(
    raw, manifest, sources, *, written_imports=False, module_prerequisites=False
):
    written_imports = written_imports or module_prerequisites
    if not raw or not raw.endswith(b"\n"):
        raise ValueError("runner output must end with a complete newline")
    metadata = {entry["path"]: entry["kind"] for entry in manifest["entries"]}
    seen_metadata, seen_sources = set(), set()
    phase = "metadata"
    summary = None
    for line in raw[:-1].split(b"\n"):
        row = strict_json(line.decode("utf-8", errors="strict"))
        if not isinstance(row, dict) or summary is not None:
            raise ValueError("record after summary or nonobject record")
        if row.get("record") == "metadata":
            path = row.get("path")
            if (
                phase != "metadata"
                or not isinstance(path, str)
                or path in seen_metadata
                or path not in metadata
            ):
                raise ValueError("unknown, repeated, or late metadata entry")
            expected = {"record": "metadata", "path": path, "kind": metadata[path]}
            if canonical(row) != canonical(expected):
                raise ValueError(f"metadata kind/fields mismatch: {path}")
            seen_metadata.add(path)
        elif row.get("record") == "source":
            phase = "source"
            path = row.get("file")
            if (
                seen_metadata != metadata.keys()
                or not isinstance(path, str)
                or path in seen_sources
                or path not in sources
            ):
                raise ValueError("incomplete metadata or unknown/repeated source")
            if canonical(row) != canonical(sources[path]):
                raise ValueError(
                    f"independent original-byte module lookup mismatch: {path}"
                )
            seen_sources.add(path)
        elif row.get("record") == "summary":
            summary = row
        else:
            raise ValueError("unknown runner record")
    expected_summary = {
        "record": "summary",
        "import_root": manifest["import_root"],
        "files": len(sources),
        "lookups": sum(len(row["lookups"]) for row in sources.values()),
        "metadata_entries": len(metadata),
        "worker_starts": 1,
        "metrics_preserved": True,
    }
    if (
        seen_metadata != metadata.keys()
        or seen_sources != sources.keys()
        or canonical(summary) != canonical(expected_summary)
    ):
        raise ValueError("incomplete capture or terminal summary mismatch")
    lookups = [lookup for row in sources.values() for lookup in row["lookups"]]
    choices = (
        [lookup["choice"] for lookup in lookups if lookup["choice"] is not None]
        if written_imports
        else lookups
    )
    outcomes = Counter(choice["outcome"] for choice in choices)
    initializers = Counter(
        initializer for choice in choices for initializer in choice["initializers"]
    )
    result = {
        "summary": expected_summary,
        "outcomes": dict(sorted(outcomes.items())),
        "initializers": dict(sorted(initializers.items())),
        "exact": True,
    }
    if written_imports:
        result["roles"] = dict(sorted(Counter(lookup["role"] for lookup in lookups).items()))
        result["exclusions"] = dict(
            sorted(Counter(lookup["exclusion"] for lookup in lookups if lookup["exclusion"]).items())
        )
    if module_prerequisites:
        coverage = Counter(row["importer"]["coverage"] for row in sources.values())
        roles = Counter(
            item["role"]
            for lookup in lookups
            for item in lookup["ordered_prerequisites"]
        )
        identities = Counter(
            lookup["destination"]["identity"]
            for lookup in lookups
            if lookup["destination"] is not None
        )
        result["importer_coverage"] = dict(sorted(coverage.items()))
        result["initializer_roles"] = dict(sorted(roles.items()))
        result["destination_identities"] = dict(sorted(identities.items()))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["stage", "qualify"])
    parser.add_argument("--cohort", choices=COHORTS, required=True)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--capture-root", type=Path, required=True)
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--runner-output", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--written-imports", action="store_true")
    parser.add_argument("--module-prerequisites", action="store_true")
    args = parser.parse_args()
    if sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        parser.error("qualification requires pinned CPython 3.12.13")
    manifest, payloads = git_manifest(args.repo, COHORTS[args.cohort])
    if args.action == "stage":
        stage_capture(args.capture_root, manifest, payloads)
        write_text_atomic(args.manifest, json.dumps(manifest, indent=2) + "\n")
        print(
            canonical(
                {
                    "cohort": args.cohort,
                    "metadata_entries": len(manifest["entries"]),
                    "source_files": manifest["source_files"],
                }
            )
        )
        return
    if args.runner_output is None or args.output is None:
        parser.error("qualify requires --runner-output and --output")
    manifest_bytes = args.manifest.read_bytes()
    if canonical(strict_json(manifest_bytes)) != canonical(manifest):
        raise ValueError(
            "staging manifest differs from independently pinned Git originals"
        )
    sources = expected_sources(
        args.capture_root,
        manifest,
        written_imports=args.written_imports,
        module_prerequisites=args.module_prerequisites,
    )
    raw = args.runner_output.read_bytes()
    result = qualify_stream(
        raw,
        manifest,
        sources,
        written_imports=args.written_imports,
        module_prerequisites=args.module_prerequisites,
    )
    verify_capture(args.capture_root, manifest)
    if args.module_prerequisites:
        schema = "fdu-captured-python-module-prerequisite-qualification/1"
    elif args.written_imports:
        schema = "fdu-captured-python-written-load-qualification/1"
    else:
        schema = "fdu-captured-python-module-qualification/1"
    result.update(
        {
            "schema": schema,
            "cohort": args.cohort,
            "commit": manifest["commit"],
            "leaf_manifest_sha256": manifest["leaf_manifest_sha256"],
            "capture_manifest_sha256": digest(manifest_bytes),
            "runner_output_sha256": digest(raw),
            "oracle": "CPython 3.12.13 FileFinder/resolve_name",
        }
    )
    write_text_atomic(args.output, json.dumps(result, indent=2) + "\n")
    print(canonical(result))


if __name__ == "__main__":
    main()

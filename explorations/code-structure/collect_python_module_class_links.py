"""Observe direct same-module Python class-base links without running the source."""

from __future__ import annotations

import argparse
import ast
import codecs
import hashlib
import json
import keyword
import subprocess
import symtable
import sys
from collections import Counter, defaultdict
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from atomic_write import write_text_atomic
from collect_python_binding_oracle import (
    original_base_evidence,
    read_refusal_baseline,
    source_span,
)
from compare_python_base_lookups import expected_lookup
from compare_python_corpus import read_blob
from compare_python_source_resolution import source_inventory


class ModuleWrites(ast.NodeVisitor):
    """Count syntactic writes in the module, including conditional writes."""

    def __init__(self):
        self.counts = Counter()
        self.wildcard_import = False

    def visit_Name(self, node):
        if isinstance(node.ctx, (ast.Store, ast.Del)):
            self.counts[node.id] += 1

    def visit_ClassDef(self, node):
        self.counts[node.name] += 1
        for value in node.decorator_list:
            self.visit(value)
        if not node.type_params:
            for value in node.bases:
                self.visit(value)
            for keyword in node.keywords:
                self.visit(keyword.value)

    def visit_FunctionDef(self, node):
        self.counts[node.name] += 1
        for value in node.decorator_list:
            self.visit(value)
        self.visit_defaults(node.args)
        if not node.type_params:
            args = node.args
            for parameter in (
                *args.posonlyargs,
                *args.args,
                *args.kwonlyargs,
                args.vararg,
                args.kwarg,
            ):
                if parameter and parameter.annotation:
                    self.visit(parameter.annotation)
            if node.returns:
                self.visit(node.returns)

    visit_AsyncFunctionDef = visit_FunctionDef

    def visit_defaults(self, arguments):
        for value in (*arguments.defaults, *arguments.kw_defaults):
            if value is not None:
                self.visit(value)

    def visit_Lambda(self, node):
        self.visit_defaults(node.args)

    def visit_comprehension(self, node):
        self.visit(node.iter)
        for condition in node.ifs:
            self.visit(condition)

    def visit_alias(self, node):
        if node.name == "*":
            self.wildcard_import = True
        else:
            self.counts[node.asname or node.name.split(".", 1)[0]] += 1

    def visit_ExceptHandler(self, node):
        if node.name:
            self.counts[node.name] += 1
        self.generic_visit(node)

    def visit_MatchAs(self, node):
        if node.name:
            self.counts[node.name] += 1
        self.generic_visit(node)

    visit_MatchStar = visit_MatchAs

    def visit_MatchMapping(self, node):
        if node.rest:
            self.counts[node.rest] += 1
        self.generic_visit(node)

    def visit_TypeAlias(self, node):
        self.visit(node.name)


class AuthoredGlobals(ast.NodeVisitor):
    """Find global statements and let CPython spell their effective bindings."""

    def __init__(self):
        self.owner = None
        self.names = defaultdict(set)

    def visit_ClassDef(self, node):
        outer, self.owner = self.owner, node.name
        for statement in node.body:
            self.visit(statement)
        self.owner = outer

    def visit_Global(self, node):
        self.names[self.owner].update(node.names)

    def compiler_names(self):
        result = set(self.names.get(None, ()))
        # The real symbol table also marks comprehension-generated bindings as
        # declared global. Probe only the authored statements in their class scopes.
        for owner, names in self.names.items():
            if owner is None:
                continue
            declarations = ", ".join(map(identifier_spelling, sorted(names)))
            scope = symtable.symtable(
                f"class {identifier_spelling(owner)}:\n    global {declarations}\n",
                "<class-globals>",
                "exec",
            )
            result.update(declared_globals(scope))
        return result


def identifier_spelling(name):
    # CPython accepts non-ASCII spellings that normalize to a reserved word. Restore
    # such a spelling before putting the normalized identifier in synthetic source.
    return (
        "".join(chr(ord(char) + 0xFEE0) for char in name)
        if keyword.iskeyword(name)
        else name
    )


def declared_globals(scope):
    return {
        symbol.get_name()
        for symbol in scope.get_symbols()
        if symbol.is_declared_global()
    }


class ModuleScope:
    def __init__(self, source, filename):
        self.filename = filename
        self.tree = ast.parse(source, filename=filename)
        self.starts = [0]
        for line in source.splitlines(keepends=True):
            self.starts.append(self.starts[-1] + len(line))
        self.bom = len(codecs.BOM_UTF8) if source.startswith(codecs.BOM_UTF8) else 0
        self.writes = ModuleWrites()
        self.writes.visit(self.tree)
        globals_ = AuthoredGlobals()
        globals_.visit(self.tree)
        self.explicit_globals = globals_.compiler_names()
        if self.explicit_globals and not self.explicit_globals <= declared_globals(
            symtable.symtable(source, filename, "exec")
        ):
            raise ValueError(
                f"{filename}: compiler omitted authored global declarations"
            )
        self.classes = {
            node.name: self.span(node)[0]
            for node in self.tree.body
            if isinstance(node, ast.ClassDef) and self.writes.counts[node.name] == 1
        }
        self.direct_owners = {
            self.span(node)[0]
            for node in self.tree.body
            if isinstance(node, ast.ClassDef) and not node.type_params
        }

    def span(self, node):
        return source_span(node, self.starts, self.bom)

    def opaque(self, name):
        return name in self.explicit_globals or self.writes.wildcard_import

    def rejection(self, base):
        name = base.get("authored_name")
        if base["class_start"] not in self.direct_owners or name is None:
            return "outside_scope"
        if expected_lookup(base) not in {None, "module_lookup"}:
            raise ValueError(
                f"{self.filename}: direct module class base has a non-module lookup"
            )
        if self.opaque(name):
            return "opaque_module_binding"
        if self.writes.counts[name] > 1:
            return "multiple_writes"
        return None


def class_links(source, filename, *, bases=None):
    """Return one decision per authored class base, including unqualified cases."""
    if bases is None:
        bases = original_base_evidence(source, filename, None)["bases"]
    scope = ModuleScope(source, filename)

    rows = []
    for base in bases:
        owner = base["class_start"]
        name = base.get("authored_name")
        target = None
        outcome = scope.rejection(base)
        if outcome is None:
            if name in scope.classes and scope.classes[name] < owner:
                outcome = "authored_class"
                target = scope.classes[name]
            else:
                outcome = "no_prior_class"
        rows.append(
            {
                "class_start": owner,
                "base_ordinal": base["base_ordinal"],
                "span": base["base_span"],
                "outcome": outcome,
                **({"target_class_start": target} if target is not None else {}),
            }
        )
    return rows


def candidate_links(candidate, source, filename):
    result = subprocess.run(
        [candidate, "--module-class-links", "--stdin"],
        input=source,
        capture_output=True,
        check=False,
        timeout=30,
    )
    if result.returncode:
        raise ValueError(
            f"candidate refused {filename} ({result.returncode}): "
            + result.stderr.decode("utf-8", errors="replace")
        )
    return json.loads(result.stdout)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True, type=Path)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--import-root", required=True, type=PurePosixPath)
    parser.add_argument("--inventory-prefix", required=True, type=PurePosixPath)
    parser.add_argument("--source-manifest-sha256", required=True)
    parser.add_argument("--refusal-baseline", type=Path)
    parser.add_argument("--candidate", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    if (
        not __debug__
        or sys.implementation.name != "cpython"
        or sys.version_info[:3] != (3, 12, 13)
    ):
        parser.error(
            "this class-link oracle requires CPython 3.12.13 without optimization"
        )
    revision, inventory = source_inventory(
        args.repo, args.commit, args.import_root, args.inventory_prefix
    )
    inventory_digest = hashlib.sha256(
        "".join(
            f"{blob}\t{path.as_posix()}\n" for path, blob in sorted(inventory.items())
        ).encode()
    ).hexdigest()
    if inventory_digest != args.source_manifest_sha256:
        parser.error(f"source manifest differs: {inventory_digest}")
    refusals = read_refusal_baseline(
        args.refusal_baseline, revision, inventory_digest, inventory
    )
    files = []
    outcomes = Counter()
    file_refusals = Counter()
    candidate = args.candidate.resolve(strict=True) if args.candidate else None
    mismatched_files = 0
    with subprocess.Popen(
        ["git", "-C", str(args.repo), "cat-file", "--batch"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as git:
        for path, blob in sorted(inventory.items()):
            if path.suffix != ".py":
                continue
            source = read_blob(git, blob)
            file = {
                "path": path.as_posix(),
                "git_blob": blob,
                "source_sha256": hashlib.sha256(source).hexdigest(),
            }
            evidence = original_base_evidence(source, file["path"], refusals.get(path))
            if "refusal" in evidence:
                file.update(evidence)
                file_refusals[evidence["refusal"]] += 1
            else:
                records = class_links(source, file["path"], bases=evidence["bases"])
                file["bases"] = records
                outcomes.update(record["outcome"] for record in records)
                if candidate:
                    actual = candidate_links(candidate, source, file["path"])
                    if actual != records:
                        mismatched_files += 1
                        file["candidate_mismatch"] = actual
            files.append(file)
        git.stdin.close()
        if git.wait() != 0:
            raise RuntimeError("Git source read failed")
    summary = {
        "files": len(files),
        "bases": sum(outcomes.values()),
        "outcomes": outcomes,
    }
    if refusals:
        summary["file_refusals"] = file_refusals
    receipt = {
        "projection": "python-module-class-base-declarations",
        "oracle": "CPython 3.12.13 AST and compiler lookup",
        "source_commit": revision,
        "source_manifest_sha256": inventory_digest,
        "summary": summary,
        "files": files,
    }
    if candidate:
        summary["mismatched_files"] = mismatched_files
        receipt["candidate_executable_sha256"] = hashlib.sha256(
            candidate.read_bytes()
        ).hexdigest()
    write_text_atomic(args.output, json.dumps(receipt, indent=2) + "\n")
    print(json.dumps(summary, sort_keys=True))
    return int(outcomes["authored_class"] == 0 or mismatched_files > 0)


if __name__ == "__main__":
    raise SystemExit(main())

"""Compare a whole-file Python extraction candidate with independent CPython facts."""

from __future__ import annotations

import argparse
import ast
import codecs
import hashlib
import io
import json
import subprocess
import sys
import tokenize
import unicodedata
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from collect_python_type_alias_oracle import alias_record
from compare_python_corpus import (
    entries,
    identity,
    native,
    read_blob,
    write_text_atomic,
)
from python_compiler_admission import (
    COMPILER_PROFILE,
    combined_outcome,
    compiler_admission,
    projection_encoding,
)


def native_syntax_records(source, filename, projection, *, compile_aliases=True):
    lines = source.splitlines(keepends=True)
    try:
        tree = ast.parse(source, filename=filename)
        encoding, _ = tokenize.detect_encoding(iter(lines).__next__)
        if encoding not in {"utf-8", "utf-8-sig"}:
            raise ValueError(f"original byte projection unavailable for {encoding}")
        if projection == "type-aliases" and compile_aliases:
            # Parsing alone admits some sources the language compiler refuses.
            # This additional gate belongs only to the new explicit projection.
            compile(source, filename, "exec", dont_inherit=True, optimize=0)
    except (SyntaxError, ValueError, RecursionError) as error:
        return None, {"kind": type(error).__name__, "message": str(error)}, None

    starts = []
    offset = 0
    for line in lines:
        starts.append(offset)
        offset += len(line)
    if starts and source.startswith(codecs.BOM_UTF8):
        starts[0] += len(codecs.BOM_UTF8)

    declaration_records = {}
    if projection in {"attributes", "members"}:
        declarations, error, count = native(source, filename)
        if error is not None:
            return None, error, count
        declaration_records = {row[3]: row for row in declarations}

    def start(node):
        return starts[node.lineno - 1] + node.col_offset

    def end(node):
        return starts[node.end_lineno - 1] + node.end_col_offset

    def span(node):
        return [start(node), end(node)]

    def optional_span(node):
        return None if node is None else span(node)

    records = []

    def written_identifier(begin, finish, normalized):
        text = source[begin:finish].decode("utf-8")
        length = 0
        for character in text:
            if not ("a" + character).isidentifier():
                break
            length += 1
        name = text[:length]
        if not name.isidentifier() or unicodedata.normalize("NFKC", name) != normalized:
            raise ValueError("CPython identifier disagrees with the source")
        return name, [begin, begin + len(name.encode("utf-8"))]

    def type_parameters(node, owner_kind):
        for index, parameter in enumerate(node.type_params):
            # Variadic AST ranges start at * or **. Tokenize locates the name;
            # identifier grammar recovers combining characters that tokenize splits.
            begin, finish = start(parameter), end(parameter)
            raw = source[begin:finish]
            lines = raw.splitlines(keepends=True)
            with io.TextIOWrapper(io.BytesIO(raw), encoding="utf-8", newline=None) as text:
                token = next(
                    t for t in tokenize.generate_tokens(text.readline) if t.type == tokenize.NAME
                )
            line, column = token.start
            name_start = (
                begin
                + sum(map(len, lines[: line - 1]))
                + len(lines[line - 1].decode("utf-8")[:column].encode("utf-8"))
            )
            name, name_span = written_identifier(name_start, finish, parameter.name)
            kind = {
                ast.TypeVar: "type_var",
                ast.TypeVarTuple: "type_var_tuple",
                ast.ParamSpec: "param_spec",
            }[type(parameter)]
            bound = parameter.bound if isinstance(parameter, ast.TypeVar) else None
            constraints = bound if isinstance(bound, ast.Tuple) else None
            records.append(
                [
                    owner_kind,
                    start(node),
                    index,
                    kind,
                    name,
                    name_span,
                    None if constraints is not None else optional_span(bound),
                    optional_span(constraints),
                    [] if constraints is None else [span(element) for element in constraints.elts],
                ]
            )

    def signature(node, owner):
        arguments = node.args

        def parameter(kind, argument, default=None):
            begin = start(argument)
            # CPython places ast.arg at the identifier. Its name is NFKC normalized,
            # so use Python's identifier grammar to recover the raw token's end.
            name, name_span = written_identifier(begin, end(argument), argument.arg)
            return [
                kind,
                name,
                name_span,
                optional_span(argument.annotation),
                optional_span(default),
            ]

        positional = [
            *(("positional_only", argument) for argument in arguments.posonlyargs),
            *(("positional_or_keyword", argument) for argument in arguments.args),
        ]
        defaults = [None] * (len(positional) - len(arguments.defaults)) + arguments.defaults
        parameters = [
            parameter(kind, argument, default)
            for (kind, argument), default in zip(positional, defaults, strict=True)
        ]
        if arguments.vararg is not None:
            parameters.append(parameter("variadic_positional", arguments.vararg))
        parameters.extend(
            parameter("keyword_only", argument, default)
            for argument, default in zip(arguments.kwonlyargs, arguments.kw_defaults, strict=True)
        )
        if arguments.kwarg is not None:
            parameters.append(parameter("variadic_keyword", arguments.kwarg))
        records.append([owner, parameters, optional_span(node.returns)])

    def class_members(node, owner):
        for member in node.body:
            if isinstance(member, (ast.FunctionDef, ast.AsyncFunctionDef)):
                _, name, _, _, _, name_start, name_end, _ = declaration_records[start(member)]
                kind = "constructor" if member.name == "__init__" else "method"
                records.append(
                    [
                        kind,
                        name,
                        name_start,
                        name_end,
                        owner,
                        isinstance(member, ast.AsyncFunctionDef),
                    ]
                )
            if isinstance(member, (ast.Assign, ast.AnnAssign)):
                targets = member.targets if isinstance(member, ast.Assign) else [member.target]
                for target in targets:
                    if isinstance(target, ast.Name):
                        begin, finish = span(target)
                        written = source[begin:finish].decode("utf-8")
                        records.append(["field", written, begin, finish, owner, False])

    def walk(node, parent=None):
        if projection == "type-aliases" and isinstance(node, ast.TypeAlias):
            records.append(alias_record(source, node, parent, span))
        if projection == "type-parameters" and isinstance(
            node, (ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef, ast.TypeAlias)
        ):
            owner_kind = {
                ast.ClassDef: "class",
                ast.FunctionDef: "function",
                ast.AsyncFunctionDef: "async_function",
                ast.TypeAlias: "type_alias",
            }[type(node)]
            type_parameters(node, owner_kind)
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            parent = start(node)
            if projection == "attributes":
                kind, name, *_ = declaration_records[parent]
                first = node.body[0]
                docstring = None
                if (
                    isinstance(first, ast.Expr)
                    and isinstance(first.value, ast.Constant)
                    and isinstance(first.value.value, str)
                ):
                    begin, finish = span(first.value)
                    docstring = [begin, finish, source[begin:finish].decode("utf-8")]
                decorators = [span(decorator) for decorator in node.decorator_list]
                bases = (
                    [span(base) for base in node.bases] if isinstance(node, ast.ClassDef) else []
                )
                records.append([kind, name, parent, docstring, decorators, bases])
            if projection == "members" and isinstance(node, ast.ClassDef):
                class_members(node, parent)
            if projection == "signatures" and isinstance(
                node, (ast.FunctionDef, ast.AsyncFunctionDef)
            ):
                signature(node, parent)
        if projection == "imports" and isinstance(node, (ast.Import, ast.ImportFrom)):
            is_from = isinstance(node, ast.ImportFrom)
            aliases = [[name.name, name.asname, start(name), end(name)] for name in node.names]
            records.append(
                [
                    "from_import" if is_from else "import",
                    node.module if is_from else None,
                    node.level if is_from else 0,
                    parent,
                    start(node),
                    end(node),
                    aliases,
                ]
            )
        for child in ast.iter_child_nodes(node):
            walk(child, parent)

    walk(tree)
    anchor = {
        "imports": 4,
        "attributes": 2,
        "members": 2,
        "signatures": 0,
        "type-parameters": 1,
        "type-aliases": 3,
    }[projection]
    records.sort(key=lambda row: row[anchor])
    return records, None, len(records)


def reference_projection(source, filename, projection, *, compiler_qa=False):
    try:
        if projection == "declarations":
            return native(source, filename)
        return native_syntax_records(source, filename, projection, compile_aliases=not compiler_qa)
    except (RecursionError, MemoryError, ValueError, IndexError, KeyError, StopIteration) as error:
        if not compiler_qa:
            raise
        return (
            None,
            {"stage": "reference_extraction", "kind": type(error).__name__, "message": str(error)},
            None,
        )


def reference_unavailable(error):
    if error is None:
        return False
    stage, kind = error.get("stage"), error.get("kind")
    # The declaration oracle reports its own token-to-source projection failures here.
    # NonUtf8 is an encoding eligibility result, independently recorded by the audit.
    return (
        stage == "reference_extraction"
        or (stage == "projection" and kind != "NonUtf8")
        or kind in {"MemoryError", "RecursionError"}
    )


def compare(binary, source, expected, error, projection, *, retain_records=False):
    mode = [] if projection == "declarations" else [f"--{projection}"]
    result = subprocess.run(
        [binary, *mode, "--stdin"],
        input=source,
        capture_output=True,
        check=False,
        timeout=30,
    )
    if result.returncode == 2:
        if result.stdout:
            raise ValueError("refused candidate emitted facts")
        if (projection == "type-aliases" or retain_records) and not result.stderr.strip():
            raise ValueError("refused candidate omitted its diagnostic")
        if projection == "type-aliases" and error is not None:
            return {
                "status": "source_refused",
                "native_error": error,
                "diagnostic": result.stderr.decode("utf-8", errors="replace").strip(),
            }
        return {
            "status": "candidate_rejected",
            "diagnostic": result.stderr.decode("utf-8", errors="replace").strip(),
            "native_error": error,
            "missing": expected,
        }
    result.check_returncode()
    if (projection == "type-aliases" or retain_records) and result.stderr:
        raise ValueError(f"successful {projection} candidate wrote stderr: {result.stderr!r}")
    observed = json.loads(result.stdout)
    width = {
        "attributes": 6,
        "members": 6,
        "imports": 7,
        "declarations": 8,
        "signatures": 3,
        "type-parameters": 9,
        "type-aliases": 6,
    }[projection]
    if not isinstance(observed, list) or any(
        not isinstance(row, list) or len(row) != width for row in observed
    ):
        raise ValueError(f"candidate must return a {projection} record array")
    if error is not None:
        return {
            "status": "oracle_unavailable",
            "native_error": error,
            "extra": observed,
        }

    expected_rows = [list(row) for row in expected]

    def key(row):
        if projection == "imports":
            return row[0], row[4], row[5]
        if projection in {"attributes", "members"}:
            return row[0], row[1], row[2]
        if projection == "signatures":
            return row[0]
        if projection == "type-parameters":
            return row[1], row[2]
        if projection == "type-aliases":
            return row[0], row[3][0]
        return identity(row)

    wanted = {key(row): row for row in expected_rows}
    if len(wanted) != len(expected_rows):
        raise ValueError("native declaration identity is not unique")
    missing = wanted.copy()
    extra = []
    disagreements = []
    matched = 0
    for row in observed:
        native_row = missing.pop(key(row), None)
        if native_row is None:
            extra.append(row)
        elif json.dumps(native_row) != json.dumps(row):
            disagreements.append({"native": native_row, "candidate": row})
        else:
            matched += 1
    exact = json.dumps(expected_rows) == json.dumps(observed)
    outcome = {
        "status": "exact" if exact else "mismatch",
        "matched": matched,
        "native_records": len(expected_rows),
        "missing": list(missing.values()),
        "extra": extra,
        "different": disagreements,
        "order_mismatch": not exact and not (missing or extra or disagreements),
    }
    if projection == "type-aliases" or retain_records:
        outcome.update(native=expected_rows, candidate=observed)
    return outcome


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--source-manifest-sha256", required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument(
        "--verified-source-dir",
        type=Path,
        help="use the original bytes staged from FDU's verified-source corpus capture",
    )
    parser.add_argument(
        "--projection",
        choices=[
            "declarations",
            "imports",
            "attributes",
            "members",
            "signatures",
            "type-parameters",
            "type-aliases",
        ],
        default="declarations",
    )
    parser.add_argument(
        "--compiler-admission",
        action="store_true",
        help="record the CPython compile-only gate separately from raw extraction",
    )
    parser.add_argument("directories", nargs="+")
    args = parser.parse_args()
    if not __debug__ or sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        parser.error("this comparison requires CPython 3.12.13 without optimization")

    if args.compiler_admission and args.projection not in {"declarations", "type-aliases"}:
        parser.error("--compiler-admission requires declarations or type-aliases")
    binary = args.candidate.resolve(strict=True)
    pinned_binary_hash = (
        hashlib.sha256(binary.read_bytes()).hexdigest()
        if args.projection == "type-aliases" or args.compiler_admission
        else None
    )
    commit = subprocess.check_output(
        [
            "git",
            "-C",
            str(args.repo),
            "rev-parse",
            "--verify",
            f"{args.commit}^{{commit}}",
        ],
        text=True,
    ).strip()
    records = sorted(entries(args.repo, commit, args.directories), key=lambda row: row["path"])
    inventory = hashlib.sha256(
        "".join(f"{row['git_blob']}\t{row['path']}\n" for row in records).encode(
            "utf-8", errors="surrogateescape"
        )
    ).hexdigest()
    if not records or inventory != args.source_manifest_sha256:
        parser.error(f"source inventory does not match the registered digest: {inventory}")

    totals = Counter()
    attribute_counts = Counter()
    member_kinds = Counter()
    parameter_roles = Counter()
    type_parameter_counts = Counter()
    compiler_counts = Counter()
    encoding_counts = Counter()
    combined_counts = Counter()
    with subprocess.Popen(
        ["git", "-C", str(args.repo), "cat-file", "--batch"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as git:
        for record in records:
            source = read_blob(git, record["git_blob"])
            candidate_source = source
            if args.verified_source_dir is not None:
                candidate_source = (args.verified_source_dir / record["path"]).read_bytes()
                if source != candidate_source:
                    raise ValueError(f"captured bytes differ from the Git blob: {record['path']}")
            if args.compiler_admission:
                compiler = compiler_admission(source, record["path"])
                encoding = projection_encoding(source)
            expected, error, native_count = reference_projection(
                source, record["path"], args.projection, compiler_qa=args.compiler_admission
            )
            try:
                outcome = compare(
                    binary,
                    candidate_source,
                    expected,
                    error,
                    args.projection,
                    retain_records=args.compiler_admission,
                )
            except (
                subprocess.SubprocessError,
                OSError,
                ValueError,
                TypeError,
                IndexError,
                KeyError,
            ) as failure:
                if not args.compiler_admission and (
                    args.projection != "type-aliases" or isinstance(failure, OSError)
                ):
                    raise
                outcome = {
                    "status": "candidate_failed",
                    "failure": str(failure),
                    "expected": expected,
                }
            if args.projection == "type-aliases" and expected is not None:
                totals["files_with_aliases"] += bool(expected)
                totals["zero_alias_files"] += not expected
                totals["owned_aliases"] += sum(row[2] is not None for row in expected)
            record.update(bytes=len(source), sha256=hashlib.sha256(source).hexdigest(), **outcome)
            if args.compiler_admission:
                reference_failed = reference_unavailable(error)
                if reference_failed:
                    record["reference_failure"] = error
                combined = combined_outcome(
                    compiler["status"],
                    encoding["status"],
                    "reference_failed" if reference_failed else outcome["status"],
                )
                record.update(
                    compiler_admission=compiler, projection_encoding=encoding, combined=combined
                )
                compiler_counts[compiler["status"]] += 1
                encoding_counts[encoding["status"]] += 1
                combined_counts[combined] += 1
            totals["files"] += 1
            totals[record["status"] + "_files"] += 1
            totals["native_records"] += native_count or 0
            totals["exact_records"] += outcome.get("matched", 0)
            if args.projection == "attributes" and expected is not None:
                counts = {
                    "docstrings": sum(
                        docstring is not None for _, _, _, docstring, _, _ in expected
                    ),
                    "decorators": sum(len(decorators) for _, _, _, _, decorators, _ in expected),
                    "positional_bases": sum(len(bases) for _, _, _, _, _, bases in expected),
                }
                record["native_attribute_counts"] = counts
                attribute_counts.update(counts)
            if args.projection == "members" and expected is not None:
                counts = Counter(row[0] for row in expected)
                record["native_member_kinds"] = counts
                member_kinds.update(counts)
            if args.projection == "signatures" and expected is not None:
                roles = Counter(
                    parameter[0] for _, parameters, _ in expected for parameter in parameters
                )
                record["native_parameter_roles"] = roles
                parameter_roles.update(roles)
            if args.projection == "type-parameters" and expected is not None:
                counts = Counter(f"kind:{row[3]}" for row in expected)
                counts.update(f"owner:{row[0]}" for row in expected)
                counts["bounds"] = sum(row[6] is not None for row in expected)
                counts["constraint_tuples"] = sum(row[7] is not None for row in expected)
                counts["constraint_elements"] = sum(len(row[8]) for row in expected)
                record["native_type_parameter_counts"] = counts
                type_parameter_counts.update(counts)
        git.stdin.close()
        if git.wait() != 0:
            raise RuntimeError("Git source read failed")
    receipt = {
        "schema": 1,
        "projection": f"python-source-{args.projection}-v1",
        "oracle": {
            "name": "CPython AST and tokenize",
            "version": sys.version.split()[0],
        },
        "candidate_executable_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "source_commit": commit,
        "source_manifest_sha256": inventory,
        "summary": totals,
        "files": records,
    }
    if (
        pinned_binary_hash is not None
        and receipt["candidate_executable_sha256"] != pinned_binary_hash
    ):
        raise ValueError("candidate changed during original-source replay")
    if args.compiler_admission:
        receipt.update(
            compiler_profile=COMPILER_PROFILE,
            compiler_admission_counts=compiler_counts,
            projection_encoding_counts=encoding_counts,
            combined_counts=combined_counts,
        )
    if args.projection == "type-aliases":
        receipt["record_fields"] = [
            "kind",
            "written_name",
            "parent",
            "statement_span",
            "name_span",
            "written_rhs_span",
        ]
    if args.verified_source_dir is not None:
        receipt["candidate_input"] = "verified-fdu-source"
    if args.projection == "attributes":
        receipt["native_attribute_counts"] = attribute_counts
    if args.projection == "members":
        receipt["native_member_kinds"] = member_kinds
    if args.projection == "signatures":
        receipt["native_parameter_roles"] = parameter_roles
    if args.projection == "type-parameters":
        receipt["native_type_parameter_counts"] = type_parameter_counts
        receipt["positive_type_parameter_witness"] = totals["native_records"] > 0
    write_text_atomic(
        args.output,
        json.dumps(receipt, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )
    print(json.dumps(totals, sort_keys=True))
    if args.compiler_admission:
        print(
            json.dumps(
                {"compiler_admission": compiler_counts, "combined": combined_counts}, sort_keys=True
            )
        )
        qualified = combined_counts["exact"] + combined_counts["compiler_refused"]
        return int(qualified != totals["files"])
    qualified_files = totals["exact_files"]
    if args.projection == "type-aliases":
        qualified_files += totals["source_refused_files"]
    return int(
        qualified_files != totals["files"]
        or (
            args.projection in {"type-parameters", "type-aliases"} and totals["native_records"] == 0
        )
    )


if __name__ == "__main__":
    sys.exit(main())

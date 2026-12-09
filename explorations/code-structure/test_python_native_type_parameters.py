"""Labelled PEP 695 facts, original bytes and strict refusal controls."""

import argparse
import codecs
import subprocess
import sys
from copy import deepcopy
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_python_native_candidate import compare, native_syntax_records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--repo", type=Path, help="read the pinned positive CPython originals")
    parser.add_argument("--output", type=Path, help="retain the positive original-source receipt")
    args = parser.parse_args()
    if not __debug__ or sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        parser.error("this comparison requires CPython 3.12.13 without optimization")
    if (args.repo is None) != (args.output is None):
        parser.error("--repo and --output must be supplied together")
    source = (
        codecs.BOM_UTF8
        + (
            "@decorate\r\n"
            "class Container[\N{KELVIN SIGN}: int, C: (str, bytes), *\r\n"
            "    Ts, ** # A comment between the variadic marker and its name.\r\n"
            "    P]:\r\n"
            "    async def convert[e\u0301: (float)](self): pass\r\n"
            "def plain[U](value):\r\n"
            "    type Local[W] = tuple[W]\r\n"
            "type Alias[V: (bool, complex)] = tuple[V, V]\r\n"
        ).encode()
    )

    def span(text):
        raw = text.encode()
        begin = source.index(raw)
        return [begin, begin + len(raw)]

    def row(owner_kind, keyword, index, kind, name, bound=None, constraints=None, elements=()):
        return [
            owner_kind,
            source.index(keyword.encode()),
            index,
            kind,
            name,
            span(name),
            None if bound is None else span(bound),
            None if constraints is None else span(constraints),
            [span(e) for e in elements],
        ]

    expected = [
        row("class", "class Container", 0, "type_var", "\N{KELVIN SIGN}", bound="int"),
        row(
            "class",
            "class Container",
            1,
            "type_var",
            "C",
            constraints="(str, bytes)",
            elements=("str", "bytes"),
        ),
        row("class", "class Container", 2, "type_var_tuple", "Ts"),
        row("class", "class Container", 3, "param_spec", "P"),
        row("async_function", "async def convert", 0, "type_var", "e\u0301", bound="float"),
        row("function", "def plain", 0, "type_var", "U"),
        row("type_alias", "type Local", 0, "type_var", "W"),
        row(
            "type_alias",
            "type Alias",
            0,
            "type_var",
            "V",
            constraints="(bool, complex)",
            elements=("bool", "complex"),
        ),
    ]
    # The one-letter C occurs earlier in Container: use the labelled parameter token.
    expected[1][5] = span("C:")
    expected[1][5][1] -= 1
    native, error, count = native_syntax_records(source, "labelled.py", "type-parameters")
    if error or native != expected or count != 8:
        raise AssertionError((native, error, expected))
    exact = compare(args.candidate, source, expected, None, "type-parameters")
    if exact["status"] != "exact":
        raise AssertionError(exact)

    wrong_kind = deepcopy(expected)
    wrong_kind[2][3] = "type_var"
    wrong_bound = deepcopy(expected)
    wrong_bound[0][6] = span("float")
    wrong_elements = deepcopy(expected)
    wrong_elements[1][8].reverse()
    wrong_owner = deepcopy(expected)
    wrong_owner[4][1] = source.index(b"def convert")
    wrong_name = deepcopy(expected)
    wrong_name[0][4] = "K"
    for wrong in (
        [],
        expected[:-1],
        expected[::-1],
        wrong_kind,
        wrong_bound,
        wrong_elements,
        wrong_owner,
        wrong_name,
    ):
        outcome = compare(args.candidate, source, wrong, None, "type-parameters")
        if outcome["status"] != "mismatch":
            raise AssertionError(outcome)
    try:
        compare(args.candidate, source, expected + expected[-1:], None, "type-parameters")
    except ValueError as error:
        if str(error) != "native declaration identity is not unique":
            raise
    else:
        raise AssertionError("duplicate expected identity was accepted")

    for text in (
        "class New[T = int]: pass\n",
        "def new[*Ts = *tuple[int]](): pass\n",
        "type New[**P = [int]] = int\n",
        "class Invalid[*Ts: int]: pass\n",
    ):
        raw = text.encode()
        _, error, _ = native_syntax_records(raw, "refused.py", "type-parameters")
        outcome = compare(args.candidate, raw, None, error, "type-parameters")
        if error is None or outcome["status"] != "candidate_rejected":
            raise AssertionError((text, error, outcome))

    # Parameter-like syntax in string constants is no declaration witness.
    string_only = b"text = 'class C[T]: pass'\n"
    native, error, count = native_syntax_records(string_only, "string.py", "type-parameters")
    if native != [] or error or count != 0:
        raise AssertionError((native, error, count))
    print(
        "Python type parameter controls passed: three kinds, four owners, original spans, strict mismatches and refusals"
    )
    if args.repo is not None:
        subprocess.run(
            [
                sys.executable,
                "-I",
                "-B",
                str(Path(__file__).with_name("compare_python_native_candidate.py")),
                "--candidate",
                str(args.candidate),
                "--projection",
                "type-parameters",
                "--repo",
                str(args.repo),
                "--commit",
                "3bb231a6a5dc02b95658877318bf61501a7209e9",
                "--source-manifest-sha256",
                "c89b1991956ce1b9968c122a9454c87c09340fb265e5fa99a02ecb28d2693f63",
                "--output",
                str(args.output),
                "Lib/test/test_type_params.py",
                "Lib/test/test_type_aliases.py",
                "Lib/test/test_inspect/inspect_stringized_annotations_pep695.py",
                "Lib/test/test_reprlib.py",
                "Lib/test/test_funcattrs.py",
            ],
            check=True,
        )


if __name__ == "__main__":
    main()
